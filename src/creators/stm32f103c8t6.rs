use crate::configs::cubemx_scripts;
use crate::creators::{CreateContext, STM32ProjectCreator, run_rendered_script};
use tracing::debug;

pub struct STM32F103C8T6;

impl STM32ProjectCreator for STM32F103C8T6 {
    fn name(&self) -> &'static str {
        "STM32F103C8T6"
    }

    fn run(&self, ctx: &CreateContext<'_>) -> anyhow::Result<()> {
        debug!(?ctx, "Running STM32F103C8T6 project creator");
        run_rendered_script("bootstrap", cubemx_scripts::stm32f103c8t6::BOOTSTRAP, ctx)?;
        run_rendered_script("generate", cubemx_scripts::GENERATE_SAVED_IOC, ctx)
    }
}
