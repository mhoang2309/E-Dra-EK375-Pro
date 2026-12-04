//! Hook of the per-key colour screens (06 / 07): queues the request on the device service
//! (`live.rs`, dry-run unless `EK375_DRY_RUN=0`).
use ek375::perkey::Request;

pub fn submit(req: &Request) {
    crate::live::send(crate::live::DeviceCmd::PerKey(req.clone()));
}
