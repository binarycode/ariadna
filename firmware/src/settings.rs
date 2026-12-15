//! The user settings in flash (design 4.6): one `sequential-storage` map
//! entry for each setting, keyed by `SettingKey::id`, on the `nvs` data
//! partition.
//!
//! Writing or erasing flash stops the code that runs from flash, the GNSS
//! UART interrupt included, so the start-up reads the settings before the
//! GNSS task starts.

use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use ariadna_core::settings::StoredValue;
use ariadna_core::settings::ValueKind;
use embassy_embedded_hal::adapter::BlockingAsync;
use embedded_storage_async::nor_flash::ReadNorFlash;
use esp_bootloader_esp_idf::partitions::DataPartitionSubType;
use esp_bootloader_esp_idf::partitions::Error as PartitionError;
use esp_bootloader_esp_idf::partitions::FlashRegion;
use esp_bootloader_esp_idf::partitions::PARTITION_TABLE_MAX_LEN;
use esp_bootloader_esp_idf::partitions::PartitionType;
use esp_bootloader_esp_idf::partitions::read_partition_table;
use esp_hal::Blocking;
use esp_hal::flash::Config as FlashConfig;
use esp_hal::flash::ConfigError as FlashConfigError;
use esp_hal::flash::Flash;
use esp_hal::peripherals::FLASH;
use sequential_storage::cache::Cache;
use sequential_storage::cache::Uncached;
use sequential_storage::map::MapConfig;
use sequential_storage::map::MapConfigError;
use sequential_storage::map::MapStorage;
use static_cell::StaticCell;

type Region = BlockingAsync<FlashRegion<'static, 'static>>;
type Map = MapStorage<u8, Region, Cache<Uncached, Uncached, Uncached, u8>>;
type StorageError = sequential_storage::Error<PartitionError>;

/// `sequential-storage` reads every item it passes into this buffer while it
/// searches, so an item larger than the buffer gives `BufferTooSmall` for all
/// keys. It is generous on purpose: items written by a later firmware with
/// wider values must not stop this build from reading its own keys. It lives
/// on the stack of `fetch` and `write`. `FlashRegion` copies through its own
/// aligned buffer, so this one needs no alignment.
const DATA_BUFFER_LEN: usize = 32;
/// The bytes that the check for a blank partition reads at a time.
const BLANK_CHUNK_LEN: u32 = 256;
const ERASED: u8 = 0xFF;

static FLASH_STORAGE: StaticCell<Flash<'static, Blocking>> = StaticCell::new();

#[derive(Debug)]
pub enum Error {
    /// The flash driver does not know the chip.
    Flash(FlashConfigError),
    /// The partition table cannot be read, or the `nvs` region cannot be made.
    PartitionTable(PartitionError),
    /// The partition table has no `nvs` data partition.
    NoPartition,
    /// The `nvs` partition is not a whole number of sectors, or has fewer than
    /// two.
    PartitionSize(MapConfigError),
    /// A read of the `nvs` region failed.
    Read(PartitionError),
    Storage(StorageError),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Flash(error) => write!(f, "flash: {error}"),
            Self::PartitionTable(error) => write!(f, "partition table: {error}"),
            Self::NoPartition => write!(f, "no nvs partition"),
            Self::PartitionSize(error) => write!(f, "nvs partition size: {error:?}"),
            Self::Read(error) => write!(f, "read: {error}"),
            Self::Storage(error) => write!(f, "{error}"),
        }
    }
}

impl From<StorageError> for Error {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

/// The settings map in the `nvs` partition.
pub struct Store {
    map: Map,
    /// What the flash holds for each key of `SettingKey::ALL`, in its order:
    /// the value that `load` read or the last `save` wrote. `None` for a key
    /// that the flash does not hold or that cannot be decoded.
    stored: [Option<StoredValue>; SettingKey::ALL.len()],
}

impl Store {
    /// Finds the `nvs` partition and opens the map on all of it.
    ///
    /// Start-up only: it takes the flash for the life of the program, and a
    /// second call panics.
    pub async fn open(flash: FLASH<'static>) -> Result<Store, Error> {
        let flash = FLASH_STORAGE.init(Flash::new(flash, FlashConfig::default()).map_err(Error::Flash)?);
        let mut table = [0; PARTITION_TABLE_MAX_LEN];
        let nvs = read_partition_table(flash, &mut table)
            .and_then(|table| table.find_partition(PartitionType::Data(DataPartitionSubType::Nvs)))
            .map_err(Error::PartitionTable)?
            .ok_or(Error::NoPartition)?;
        let config = MapConfig::try_new(0..nvs.len()).map_err(Error::PartitionSize)?;
        let region = nvs.as_flash_region(flash).map_err(Error::PartitionTable)?;
        log::info!("settings: nvs at {:#x}, {} bytes", nvs.offset(), nvs.len());
        Ok(Store {
            map: MapStorage::new(BlockingAsync::new(region), config, Cache::new_uncached()),
            stored: [None; SettingKey::ALL.len()],
        })
    }

    /// Reads each setting. A missing key keeps the default, and so does a
    /// value that does not decode or that `Settings::set_stored` rejects.
    ///
    /// Data that is not our map (`sequential-storage` still finds it
    /// corrupted after its own repair, or it finds none of our keys in a
    /// partition that is not blank) is erased once, and the settings are the
    /// defaults. An `Err` means the flash cannot be used.
    pub async fn load(&mut self) -> Result<Settings, Error> {
        let mut settings = Settings::DEFAULT;
        let mut found = false;
        let mut corrupted = false;
        for (key, stored) in SettingKey::ALL.into_iter().zip(&mut self.stored) {
            *stored = None;
            match fetch(&mut self.map, key).await {
                Ok(None) => {}
                Ok(Some(value)) => {
                    found = true;
                    *stored = Some(value);
                    if settings.set_stored(key, value).is_err() {
                        log::warn!("settings: bad value for {}, default used", key.name());
                    }
                }
                // An entry shorter than the key's kind. A longer entry is
                // not an error: the value is read from its first bytes.
                Err(sequential_storage::Error::SerializationError(_)) => {
                    found = true;
                    log::warn!("settings: bad value for {}, default used", key.name());
                }
                Err(sequential_storage::Error::Corrupted { .. }) => {
                    corrupted = true;
                    break;
                }
                Err(error) => return Err(error.into()),
            }
        }
        // The partition on the board held ESP-IDF NVS pages, which
        // `sequential-storage` reads as an empty map without an error and
        // would later write over.
        if corrupted || (!found && !self.is_blank().await?) {
            return self.erase().await;
        }
        Ok(settings)
    }

    /// Writes the settings whose stored value differs from what the flash
    /// holds. A failure keeps the old record of that key, so the next save
    /// tries again.
    pub async fn save(&mut self, settings: &Settings) {
        let mut wrote = false;
        for (key, stored) in SettingKey::ALL.into_iter().zip(&mut self.stored) {
            let value = settings.stored(key);
            if *stored == Some(value) {
                continue;
            }
            if let Err(error) = write(&mut self.map, key, value).await {
                log::warn!("settings: save failed: {error}");
                return;
            }
            *stored = Some(value);
            wrote = true;
        }
        if wrote {
            log::info!("settings saved");
        }
    }

    async fn erase(&mut self) -> Result<Settings, Error> {
        self.stored = [None; SettingKey::ALL.len()];
        self.map.erase_all().await?;
        log::warn!("settings: unreadable, erased");
        Ok(Settings::DEFAULT)
    }

    async fn is_blank(&mut self) -> Result<bool, Error> {
        let mut chunk = [0; BLANK_CHUNK_LEN as usize];
        for offset in self.map.flash_range().step_by(chunk.len()) {
            self.map.flash().read(offset, &mut chunk).await.map_err(Error::Read)?;
            if chunk.iter().any(|&byte| byte != ERASED) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Opens the store and reads the settings. Without a usable flash the
/// settings are the defaults and stay in RAM only.
///
/// Start-up only, as [`Store::open`].
pub async fn load(flash: FLASH<'static>) -> (Option<Store>, Settings) {
    let mut store = match Store::open(flash).await {
        Ok(store) => store,
        Err(error) => return no_storage(&error),
    };
    match store.load().await {
        Ok(settings) => (Some(store), settings),
        Err(error) => no_storage(&error),
    }
}

fn no_storage(error: &Error) -> (Option<Store>, Settings) {
    log::warn!("settings: no storage: {error}");
    (None, Settings::DEFAULT)
}

async fn fetch(map: &mut Map, key: SettingKey) -> Result<Option<StoredValue>, StorageError> {
    let mut buffer = [0; DATA_BUFFER_LEN];
    let id = key.id();
    Ok(match key.kind() {
        ValueKind::U8 => map.fetch_item::<u8>(&mut buffer, &id).await?.map(StoredValue::U8),
        ValueKind::I16 => map.fetch_item::<i16>(&mut buffer, &id).await?.map(StoredValue::I16),
        ValueKind::U16 => map.fetch_item::<u16>(&mut buffer, &id).await?.map(StoredValue::U16),
    })
}

async fn write(map: &mut Map, key: SettingKey, value: StoredValue) -> Result<(), StorageError> {
    let mut buffer = [0; DATA_BUFFER_LEN];
    let id = key.id();
    match value {
        StoredValue::U8(value) => map.store_item(&mut buffer, &id, &value).await,
        StoredValue::I16(value) => map.store_item(&mut buffer, &id, &value).await,
        StoredValue::U16(value) => map.store_item(&mut buffer, &id, &value).await,
    }
}
