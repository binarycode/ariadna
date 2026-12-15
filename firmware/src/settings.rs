//! The user settings in flash (design 4.6): one `sequential-storage` map
//! entry for each setting, keyed by `SettingKey::id`, on the `nvs` data
//! partition.
//!
//! Writing or erasing flash stops the code that runs from flash, the GNSS
//! UART interrupt included, so the start-up reads the settings before the
//! GNSS task starts.

use ariadna_core::esp_nvs::PAGE_HEADER_LEN;
use ariadna_core::esp_nvs::PAGE_LEN;
use ariadna_core::esp_nvs::is_esp_idf_nvs_page;
use ariadna_core::settings::SettingKey;
use ariadna_core::settings::Settings;
use ariadna_core::settings::StoredValue;
use ariadna_core::settings::ValueKind;
use embassy_embedded_hal::adapter::BlockingAsync;
use embedded_storage_async::nor_flash::NorFlash;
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
use static_cell::ConstStaticCell;
use static_cell::StaticCell;

type Region = BlockingAsync<FlashRegion<'static, 'static>>;
type Map = MapStorage<u8, Region, Cache<Uncached, Uncached, Uncached, u8>>;
type StorageError = sequential_storage::Error<PartitionError>;

/// `sequential-storage` 8 marks a used page with one flash word at its start
/// and one at its end.
const PAGE_MARKERS_LEN: usize = 2 * <Region as NorFlash>::WRITE_SIZE;
/// `sequential-storage` reads every item it passes into this buffer while it
/// searches, and gives `BufferTooSmall` for all keys when an item does not
/// fit. It reads an item only when its header says that it fits in one page
/// (a flash sector) between the page markers, and `store_item` refuses a
/// larger one, so no item, even one that a later firmware wrote, has more
/// data than a sector less the markers and the item header: 4096 - 8 - 8 =
/// 4080 bytes, already a whole number of flash words. `FlashRegion` copies
/// through its own aligned buffer, so this one needs no alignment.
const DATA_BUFFER_LEN: usize = <Region as NorFlash>::ERASE_SIZE - PAGE_MARKERS_LEN - Map::item_overhead_size() as usize;

static FLASH_STORAGE: StaticCell<Flash<'static, Blocking>> = StaticCell::new();
/// The data buffer of the `Store`, outside the stack.
static DATA_BUFFER: ConstStaticCell<[u8; DATA_BUFFER_LEN]> = ConstStaticCell::new([0; DATA_BUFFER_LEN]);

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
    /// The data buffer of `fetch` and `write`.
    buffer: &'static mut [u8; DATA_BUFFER_LEN],
    /// What the flash holds for each key of `SettingKey::ALL`, in its order:
    /// the value that `load` read or the last `save` wrote. `None` for a key
    /// that the flash does not hold or that cannot be decoded.
    stored: [Option<StoredValue>; SettingKey::ALL.len()],
}

impl Store {
    /// Finds the `nvs` partition and opens the map on all of it.
    ///
    /// Start-up only: it takes the flash and the data buffer for the life of
    /// the program, and a second call panics.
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
            buffer: DATA_BUFFER.take(),
            stored: [None; SettingKey::ALL.len()],
        })
    }

    /// Reads each setting. A missing key keeps the default, and so does a
    /// value that does not decode or that `Settings::set_stored` rejects.
    ///
    /// Data that is not our map is erased once, and the settings are the
    /// defaults: `sequential-storage` still finds it corrupted after its own
    /// repair, or it finds none of our keys and some sector starts with an
    /// ESP-IDF NVS page header. Without our keys and without such a header
    /// the data stays: it may be a map of a later firmware that holds only
    /// newer keys, and saves add ours to it. An `Err` means the flash cannot
    /// be used.
    pub async fn load(&mut self) -> Result<Settings, Error> {
        let mut settings = Settings::DEFAULT;
        let mut found = false;
        let mut corrupted = false;
        for (key, stored) in SettingKey::ALL.into_iter().zip(&mut self.stored) {
            *stored = None;
            match fetch(&mut self.map, self.buffer, key).await {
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
        // The partition on the board held factory ESP-IDF NVS pages, which
        // `sequential-storage` reads as an empty map without an error and
        // would later write over.
        if corrupted || (!found && self.holds_esp_idf_nvs().await?) {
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
            if let Err(error) = write(&mut self.map, self.buffer, key, value).await {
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

    /// Whether some sector of the partition starts with an ESP-IDF NVS page
    /// header. A page of our map never does (see `is_esp_idf_nvs_page`).
    async fn holds_esp_idf_nvs(&mut self) -> Result<bool, Error> {
        let mut header = [0; PAGE_HEADER_LEN];
        for offset in self.map.flash_range().step_by(PAGE_LEN as usize) {
            self.map.flash().read(offset, &mut header).await.map_err(Error::Read)?;
            if is_esp_idf_nvs_page(&header) {
                return Ok(true);
            }
        }
        Ok(false)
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

async fn fetch(map: &mut Map, buffer: &mut [u8], key: SettingKey) -> Result<Option<StoredValue>, StorageError> {
    let id = key.id();
    Ok(match key.kind() {
        ValueKind::U8 => map.fetch_item::<u8>(buffer, &id).await?.map(StoredValue::U8),
        ValueKind::I16 => map.fetch_item::<i16>(buffer, &id).await?.map(StoredValue::I16),
        ValueKind::U16 => map.fetch_item::<u16>(buffer, &id).await?.map(StoredValue::U16),
    })
}

async fn write(map: &mut Map, buffer: &mut [u8], key: SettingKey, value: StoredValue) -> Result<(), StorageError> {
    let id = key.id();
    match value {
        StoredValue::U8(value) => map.store_item(buffer, &id, &value).await,
        StoredValue::I16(value) => map.store_item(buffer, &id, &value).await,
        StoredValue::U16(value) => map.store_item(buffer, &id, &value).await,
    }
}
