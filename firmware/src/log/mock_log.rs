use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::ILog;

mockall::mock! {
    pub Log {}

    impl ILog for Log {
        fn trace(&self, message: &str);
        fn debug(&self, message: &str);
        fn info(&self, message: &str);
        fn warn(&self, message: &str);
        fn error(&self, message: &str);
    }
}

impl<M: Module> Component<M> for MockLog {
    type Interface = dyn ILog;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
