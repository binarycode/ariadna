use std::thread::JoinHandle;

use anyhow::Result;
use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::IStatusScreen;

mockall::mock! {
    pub StatusScreen {}

    impl IStatusScreen for StatusScreen {
        fn run(&self) -> Result<JoinHandle<()>>;
    }
}

impl<M: Module> Component<M> for MockStatusScreen {
    type Interface = dyn IStatusScreen;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
