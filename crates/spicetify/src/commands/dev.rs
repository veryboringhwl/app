use crate::context::AppContext;
use crate::error::Result;
use crate::fl;
use crate::spotify::{lifecycle, scan};

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    lifecycle::stop(ctx)?;

    let offline_bnk = ctx.offline_bnk_dir.join("offline.bnk");
    let mut data = std::fs::read(&offline_bnk)?;
    patch_developer_mode(&mut data)?;
    std::fs::write(&offline_bnk, &data)?;

    lifecycle::start(ctx)?;

    tracing::info!("{}", fl!("app-developer-enabled"));
    Ok(())
}

const DEVTOOLS_TARGET: &[u8] = b"app-developer";
const DEVTOOLS_ENABLED: u8 = b'2';

fn patch_developer_mode(data: &mut [u8]) -> Result<()> {
    let first = scan::find_subslice(data, DEVTOOLS_TARGET)
        .map(|position| position + DEVTOOLS_TARGET.len() + 1);
    let last = scan::rfind_subslice(data, DEVTOOLS_TARGET)
        .map(|position| position + DEVTOOLS_TARGET.len() + 2);

    let mut patched = false;
    for offset in [first, last].into_iter().flatten() {
        patched |= enable_devtools_at(data, offset)?;
    }

    if !patched {
        return Err(anyhow::anyhow!(fl!("app-developer-not-found")));
    }

    Ok(())
}

fn enable_devtools_at(data: &mut [u8], offset: usize) -> Result<bool> {
    let byte = data.get_mut(offset).ok_or_else(|| {
        anyhow::anyhow!("devtools flag offset {offset} is outside the offline.bnk snapshot")
    })?;

    match *byte {
        b'0'..=b'9' => {
            *byte = DEVTOOLS_ENABLED;
            Ok(true)
        }
        other => Err(anyhow::anyhow!(
            "unexpected devtools flag {other:#04x} at offline.bnk offset {offset}"
        )),
    }
}
