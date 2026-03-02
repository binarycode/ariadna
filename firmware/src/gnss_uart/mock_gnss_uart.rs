use anyhow::Result;
use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::IGnssUart;

mockall::mock! {
    pub GnssUart {}
    impl IGnssUart for GnssUart {
        fn read(&self) -> Result<String>;
    }
}

impl<M: Module> Component<M> for MockGnssUart {
    type Interface = dyn IGnssUart;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
