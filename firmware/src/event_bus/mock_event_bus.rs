use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;

use anyhow::Result;
use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::Event;
use crate::IEventBus;
use crate::Topic;

mockall::mock! {
    pub EventBus {}

    impl IEventBus for EventBus {
        fn init(&self) -> Result<()>;
        fn run(&self) -> Result<()>;
        fn sender(&self) -> Result<Sender<Arc<Event>>>;
        fn subscribe(&self, topics: BTreeSet<Topic>) -> Result<Receiver<Arc<Event>>>;
    }
}

impl<M: Module> Component<M> for MockEventBus {
    type Interface = dyn IEventBus;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
