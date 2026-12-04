//! Stub hook for the per-key colour screens (06 / 07). The coordinator connects it to the device
//! service; until then it only logs. Nothing is written to the keyboard from here.
use ek375::perkey::Request;

pub fn submit(req: &Request) {
    let painted = req.colors.iter().flatten().count();
    let seq = req.sequence();
    eprintln!(
        "[perkey] {:?} {:?}: {painted} painted keys -> {} reports on {:?}",
        req.kind,
        req.action,
        seq.reports.len(),
        seq.channel
    );
}
