use std::thread::JoinHandle;

use anyhow::Result;
use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::IGnss;

mockall::mock! {
    pub Gnss {}
    impl IGnss for Gnss {
        fn run(&self) -> Result<JoinHandle<()>>;
    }
}

impl<M: Module> Component<M> for MockGnss {
    type Interface = dyn IGnss;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
