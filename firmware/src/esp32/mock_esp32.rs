use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::IEsp32;

mockall::mock! {
    pub Esp32 {}

    impl IEsp32 for Esp32 {
        fn init(&self);
        fn halt(&self);
        fn sleep(&self, ms: u32);
    }
}

impl<M: Module> Component<M> for MockEsp32 {
    type Interface = dyn IEsp32;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
