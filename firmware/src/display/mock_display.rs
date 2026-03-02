use anyhow::Result;
use shaku::Component;
use shaku::Module;
use shaku::ModuleBuildContext;

use crate::Color;
use crate::IDisplay;

mockall::mock! {
    pub Display {}

    impl IDisplay for Display {
        fn clear(&self, color: Color) -> Result<()>;
        fn draw_text(&self, text: &str, x: i32, y: i32, fg: Color, bg: Option<Color>) -> Result<()>;
    }
}

impl<M: Module> Component<M> for MockDisplay {
    type Interface = dyn IDisplay;
    type Parameters = ();

    fn build(_: &mut ModuleBuildContext<M>, _: Self::Parameters) -> Box<Self::Interface> {
        Box::new(Self::default())
    }
}
