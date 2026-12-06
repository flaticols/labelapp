use async_channel::{Receiver, Sender};
use ptouch_core::device::{BROTHER_VENDOR_ID, DeviceFlags, DeviceInfo, find_device};
use ptouch_core::status::PrinterStatus;
use ptouch_core::{CancellationToken, PrintOutcome, PrintQuality, PtouchDevice};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const PASSIVE_POLL_INTERVAL: Duration = Duration::from_millis(2500);
const PTE720BT_PID: u16 = 0x224a;
const PRINT_CANCELLED: &str = "Print job cancelled";

/// USB-detected printer and its most recent status, if the device replied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterSnapshot {
    pub model_name: String,
    pub vid: u16,
    pub pid: u16,
    pub max_px: u16,
    pub dpi: u16,
    pub flags: DeviceFlags,
    pub status: Option<PrinterStatus>,
    pub error_message: Option<String>,
}

impl PrinterSnapshot {
    fn from_probe(
        info: &DeviceInfo,
        status: Option<PrinterStatus>,
        probe_error: Option<String>,
    ) -> Self {
        let error_message = status
            .as_ref()
            .filter(|status| status.has_error())
            .map(PrinterStatus::error_description)
            .or(probe_error)
            .or_else(|| {
                status
                    .is_none()
                    .then(|| "No status returned by printer".to_string())
            });
        Self {
            model_name: info.name.to_string(),
            vid: info.vid,
            pid: info.pid,
            max_px: info.max_px,
            dpi: info.dpi,
            flags: info.flags,
            status,
            error_message,
        }
    }

    pub fn loaded_tape(&self) -> Option<&PrinterStatus> {
        self.status
            .as_ref()
            .filter(|status| status.media_width > 0 && status.media_type != 0)
    }

    pub fn device_info(&self) -> DeviceInfo {
        find_device(self.vid, self.pid)
            .cloned()
            .unwrap_or(DeviceInfo {
                vid: self.vid,
                pid: self.pid,
                name: "PT-E720BT",
                max_px: self.max_px,
                dpi: self.dpi,
                flags: self.flags,
            })
    }

    pub fn supports_precut(&self) -> bool {
        self.flags.contains(DeviceFlags::HAS_PRECUT)
    }
}

/// Printer model and cassette width the raster jobs were rendered for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintTarget {
    pub vid: u16,
    pub pid: u16,
    pub media_width_mm: u8,
}

/// Commands sent from the GPUI main thread to the background USB worker.
#[derive(Debug)]
pub enum PrinterCommand {
    Refresh,
    PrintJobs {
        jobs: Vec<Vec<Vec<u8>>>,
        chain_print: bool,
        precut: bool,
        target: PrintTarget,
        token: CancellationToken,
    },
    FeedAndCut,
}

/// Events pushed from the USB worker back to the GPUI app.
#[derive(Debug, Clone)]
pub enum PrinterEvent {
    Disconnected,
    Connected(PrinterSnapshot),
    PrintProgress { current: usize, total: usize },
    PrintFinished { printed: usize, unconfirmed: bool },
    PrintFailed(String),
    FeedCutFinished,
    Error(String),
}

/// Background USB printer worker handle.
pub struct PrinterService {
    cmd_tx: mpsc::Sender<PrinterCommand>,
    pub events_rx: Receiver<PrinterEvent>,
}

impl PrinterService {
    pub fn spawn() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<PrinterCommand>();
        let (evt_tx, evt_rx) = async_channel::unbounded::<PrinterEvent>();

        thread::Builder::new()
            .name("ptouch-usb-worker".to_string())
            .spawn(move || worker_loop(cmd_rx, evt_tx))
            .expect("spawn ptouch usb worker");

        Self {
            cmd_tx,
            events_rx: evt_rx,
        }
    }

    #[doc(hidden)]
    pub fn inert() -> (Self, mpsc::Receiver<PrinterCommand>, Sender<PrinterEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::channel::<PrinterCommand>();
        let (evt_tx, evt_rx) = async_channel::unbounded::<PrinterEvent>();
        (
            Self {
                cmd_tx,
                events_rx: evt_rx,
            },
            cmd_rx,
            evt_tx,
        )
    }

    pub fn refresh(&self) {
        let _ = self.cmd_tx.send(PrinterCommand::Refresh);
    }

    /// Queue a batch and return a token that can cancel it before or during printing.
    pub fn print_jobs(
        &self,
        jobs: Vec<Vec<Vec<u8>>>,
        chain_print: bool,
        precut: bool,
        target: PrintTarget,
    ) -> Result<CancellationToken, String> {
        if jobs.is_empty() || jobs.iter().any(Vec::is_empty) {
            return Err("Print jobs must contain raster lines".to_string());
        }

        let token = CancellationToken::default();
        self.cmd_tx
            .send(PrinterCommand::PrintJobs {
                jobs,
                chain_print,
                precut,
                target,
                token: token.clone(),
            })
            .map_err(|_| "Printer worker is unavailable".to_string())?;
        Ok(token)
    }

    pub fn feed_and_cut(&self) {
        let _ = self.cmd_tx.send(PrinterCommand::FeedAndCut);
    }
}

fn find_connected_usb_id() -> Option<(u16, u16)> {
    let devices = rusb::devices().ok()?;
    let mut fallback: Option<(u16, u16)> = None;

    for dev in devices.iter() {
        let Ok(desc) = dev.device_descriptor() else {
            continue;
        };
        if desc.vendor_id() != BROTHER_VENDOR_ID {
            continue;
        }
        let pid = desc.product_id();
        if let Some(info) = find_device(BROTHER_VENDOR_ID, pid) {
            if info.flags.contains(DeviceFlags::PLITE) {
                continue;
            }
            if pid == PTE720BT_PID {
                return Some((BROTHER_VENDOR_ID, pid));
            }
            if fallback.is_none() {
                fallback = Some((BROTHER_VENDOR_ID, pid));
            }
        }
    }

    fallback
}

fn probe_snapshot(info: &DeviceInfo) -> PrinterSnapshot {
    let (status, error) = match PtouchDevice::open(info.vid, info.pid) {
        Ok(mut device) => {
            // Init queries status and keeps the response even if the printer isn't ready.
            let error = device
                .init()
                .err()
                .map(|err| format!("Printer init failed: {err}"));
            let status = device.status().cloned();
            let _ = device.close();
            (status, error)
        }
        Err(err) => (None, Some(format!("USB open failed: {err}"))),
    };
    PrinterSnapshot::from_probe(info, status, error)
}

fn worker_loop(cmd_rx: mpsc::Receiver<PrinterCommand>, evt_tx: Sender<PrinterEvent>) {
    let mut last_usb_id: Option<(u16, u16)> = None;

    // Initial probe on startup.
    emit_refresh(&evt_tx, &mut last_usb_id);

    loop {
        match cmd_rx.recv_timeout(PASSIVE_POLL_INTERVAL) {
            Ok(cmd) => handle_command(cmd, &evt_tx, &mut last_usb_id),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let current_id = find_connected_usb_id();
                if current_id != last_usb_id {
                    if current_id.is_none() {
                        last_usb_id = None;
                        let _ = evt_tx.send_blocking(PrinterEvent::Disconnected);
                    } else {
                        emit_refresh(&evt_tx, &mut last_usb_id);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn emit_refresh(evt_tx: &Sender<PrinterEvent>, last_usb_id: &mut Option<(u16, u16)>) {
    let info = find_connected_usb_id().and_then(|(vid, pid)| find_device(vid, pid));
    let event = if let Some(info) = info {
        *last_usb_id = Some((info.vid, info.pid));
        PrinterEvent::Connected(probe_snapshot(info))
    } else {
        *last_usb_id = None;
        PrinterEvent::Disconnected
    };
    let _ = evt_tx.send_blocking(event);
}

fn validate_print_target(target: PrintTarget, connected: Option<(u16, u16)>) -> Result<(), String> {
    let Some((vid, pid)) = connected else {
        return Err("No Brother P-Touch printer connected via USB".to_string());
    };
    if (vid, pid) != (target.vid, target.pid) {
        return Err(format!(
            "USB printer changed (expected {:04x}:{:04x}, found {vid:04x}:{pid:04x}). Refresh the printer and try again.",
            target.vid, target.pid
        ));
    }
    Ok(())
}

fn validate_print_media(
    status: Option<&PrinterStatus>,
    expected_width_mm: u8,
) -> Result<(), String> {
    let status = status
        .ok_or_else(|| "Could not verify the loaded cassette: no printer status".to_string())?;
    if status.media_width == 0 || status.media_type == 0 {
        return Err("No cassette loaded in the printer".to_string());
    }
    if status.media_width != expected_width_mm {
        return Err(format!(
            "Cassette width changed: expected {expected_width_mm} mm, found {} mm. Refresh the printer and try again.",
            status.media_width
        ));
    }
    Ok(())
}

/// Resolve `(chain_print, precut)` sent per label to `ptouch-core`.
///
/// Intermediate labels in a batch (`current < total`) always finalize with
/// form-feed (`job_chain = true`, `0x0C` on standard P-Touch printers) so the
/// printer does not eject a blank leader/trailer between copies and pre-cut
/// a blank strip before every subsequent copy. When auto-cut is active
/// (`!chain_print`), hardware auto-cut (`precut = true`, `ESC i M 0x40`) stays
/// enabled on every label and only the final label (`current == total`)
/// finalizes with feed/eject (`job_chain = false`, `0x1A`).
fn batch_job_flags(current: usize, total: usize, chain_print: bool, precut: bool) -> (bool, bool) {
    (chain_print || current < total, precut || !chain_print)
}

fn print_batch(
    dev: &mut PtouchDevice,
    jobs: &[Vec<Vec<u8>>],
    chain_print: bool,
    precut: bool,
    media_width_mm: u8,
    token: &CancellationToken,
    evt_tx: &Sender<PrinterEvent>,
) -> Result<PrinterEvent, String> {
    dev.set_cancellation_token(token.clone());
    dev.init()
        .map_err(|e| format!("Printer init failed: {e}"))?;
    if token.is_cancelled() {
        return Err(PRINT_CANCELLED.to_string());
    }
    validate_print_media(dev.status(), media_width_mm)?;

    let total = jobs.len();
    let mut unconfirmed = false;
    for (idx, lines) in jobs.iter().enumerate() {
        if token.is_cancelled() {
            return Err(PRINT_CANCELLED.to_string());
        }
        let current = idx + 1;
        let _ = evt_tx.send_blocking(PrinterEvent::PrintProgress { current, total });
        let (job_chain, job_precut) = batch_job_flags(current, total, chain_print, precut);
        match dev.print_raster_outcome(lines, job_chain, job_precut, PrintQuality::Standard) {
            Ok(PrintOutcome::Completed) => {}
            Ok(PrintOutcome::SubmittedUnconfirmed) => unconfirmed = true,
            Err(e) => return Err(format!("Print error on label {current}: {e}")),
        }
    }
    Ok(PrinterEvent::PrintFinished {
        printed: total,
        unconfirmed,
    })
}

fn handle_command(
    cmd: PrinterCommand,
    evt_tx: &Sender<PrinterEvent>,
    last_usb_id: &mut Option<(u16, u16)>,
) {
    match cmd {
        PrinterCommand::Refresh => {
            emit_refresh(evt_tx, last_usb_id);
        }
        PrinterCommand::FeedAndCut => {
            let Some((vid, pid)) = find_connected_usb_id() else {
                let _ = evt_tx.send_blocking(PrinterEvent::Error(
                    "No Brother P-Touch printer found on USB".to_string(),
                ));
                return;
            };
            match PtouchDevice::open(vid, pid) {
                Ok(mut dev) => {
                    let res = dev.init().and_then(|_| dev.feed_and_cut());
                    let _ = dev.close();
                    match res {
                        Ok(()) => {
                            let _ = evt_tx.send_blocking(PrinterEvent::FeedCutFinished);
                        }
                        Err(e) => {
                            let _ = evt_tx.send_blocking(PrinterEvent::Error(format!(
                                "Feed & Cut failed: {e}"
                            )));
                        }
                    }
                }
                Err(e) => {
                    let _ = evt_tx.send_blocking(PrinterEvent::Error(format!(
                        "Could not open USB printer: {e}"
                    )));
                }
            }
        }
        PrinterCommand::PrintJobs {
            jobs,
            chain_print,
            precut,
            target,
            token,
        } => {
            let connected = if token.is_cancelled() {
                None
            } else {
                find_connected_usb_id()
            };
            if token.is_cancelled() {
                let _ =
                    evt_tx.send_blocking(PrinterEvent::PrintFailed(PRINT_CANCELLED.to_string()));
                return;
            }

            let result = validate_print_target(target, connected).and_then(|()| {
                // Open by the exact target IDs, even if USB enumeration changes after discovery.
                let mut dev = PtouchDevice::open(target.vid, target.pid)
                    .map_err(|e| format!("USB open failed: {e}"))?;
                let result = print_batch(
                    &mut dev,
                    &jobs,
                    chain_print,
                    precut,
                    target.media_width_mm,
                    &token,
                    evt_tx,
                );
                let _ = dev.close();
                result
            });
            let _ = evt_tx.send_blocking(result.unwrap_or_else(PrinterEvent::PrintFailed));
            emit_refresh(evt_tx, last_usb_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ptouch_core::status::STATUS_PACKET_SIZE;

    const TARGET: PrintTarget = PrintTarget {
        vid: BROTHER_VENDOR_ID,
        pid: PTE720BT_PID,
        media_width_mm: 12,
    };

    fn manual_service() -> (
        PrinterService,
        mpsc::Receiver<PrinterCommand>,
        Sender<PrinterEvent>,
    ) {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, events_rx) = async_channel::unbounded();
        (PrinterService { cmd_tx, events_rx }, cmd_rx, evt_tx)
    }

    #[test]
    fn queued_cancellation_fails_only_that_batch_without_refreshing() {
        let (service, cmd_rx, evt_tx) = manual_service();
        let queued_target = PrintTarget { pid: 0, ..TARGET };
        let first = service
            .print_jobs(vec![vec![vec![0]]], true, false, queued_target)
            .unwrap();
        let second = service
            .print_jobs(vec![vec![vec![0]]], false, false, TARGET)
            .unwrap();
        first.cancel();

        let mut last_usb_id = Some((TARGET.vid, TARGET.pid));
        handle_command(cmd_rx.try_recv().unwrap(), &evt_tx, &mut last_usb_id);
        assert!(matches!(
            service.events_rx.try_recv(),
            Ok(PrinterEvent::PrintFailed(message)) if message == PRINT_CANCELLED
        ));
        assert!(service.events_rx.is_empty());
        assert_eq!(last_usb_id, Some((TARGET.vid, TARGET.pid)));

        let PrinterCommand::PrintJobs { token, target, .. } = cmd_rx.try_recv().unwrap() else {
            panic!("expected a second print command");
        };
        assert_eq!(target, TARGET);
        assert!(!token.is_cancelled());
        second.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn empty_print_jobs_are_not_enqueued() {
        let (service, cmd_rx, _) = manual_service();
        assert!(service.print_jobs(vec![], false, false, TARGET).is_err());
        assert!(
            service
                .print_jobs(vec![vec![]], false, false, TARGET)
                .is_err()
        );
        assert!(matches!(cmd_rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }

    #[test]
    fn enqueue_fails_when_worker_is_gone() {
        let (service, cmd_rx, _) = manual_service();
        drop(cmd_rx);
        assert!(
            service
                .print_jobs(vec![vec![vec![0]]], false, false, TARGET)
                .is_err()
        );
    }

    #[test]
    fn print_target_requires_matching_vid_and_pid() {
        assert!(validate_print_target(TARGET, Some((TARGET.vid, TARGET.pid))).is_ok());
        assert!(validate_print_target(TARGET, None).is_err());
        assert!(validate_print_target(TARGET, Some((TARGET.vid, 0))).is_err());
        assert!(validate_print_target(TARGET, Some((0, TARGET.pid))).is_err());
    }

    #[test]
    fn hardware_identity_survives_an_unavailable_status() {
        let info = find_device(TARGET.vid, TARGET.pid).unwrap();
        let snapshot = PrinterSnapshot::from_probe(info, None, Some("USB open failed".into()));

        assert_eq!(snapshot.model_name, info.name);
        assert_eq!((snapshot.vid, snapshot.pid), (TARGET.vid, TARGET.pid));
        assert_eq!((snapshot.max_px, snapshot.dpi), (info.max_px, info.dpi));
        assert_eq!(snapshot.error_message.as_deref(), Some("USB open failed"));
        assert!(snapshot.status.is_none());
        assert!(snapshot.loaded_tape().is_none());
    }

    #[test]
    fn status_without_tape_still_reports_battery_and_printer_error() {
        let info = find_device(TARGET.vid, TARGET.pid).unwrap();
        let mut packet = [0; STATUS_PACKET_SIZE];
        packet[6] = 3;
        packet[8] = 1; // No media.
        let status = PrinterStatus::from_bytes(&packet).unwrap();
        let error = status.error_description();
        let snapshot = PrinterSnapshot::from_probe(info, Some(status), Some("init failed".into()));

        assert_eq!(snapshot.status.as_ref().unwrap().battery_level, 3);
        assert!(snapshot.loaded_tape().is_none());
        assert_eq!(snapshot.error_message.as_deref(), Some(error.as_str()));

        packet[8] = 0;
        packet[10] = TARGET.media_width_mm;
        packet[11] = 1;
        let status = PrinterStatus::from_bytes(&packet).unwrap();
        let snapshot = PrinterSnapshot::from_probe(info, Some(status), None);
        assert_eq!(
            snapshot.loaded_tape().unwrap().media_width,
            TARGET.media_width_mm
        );
        assert!(snapshot.error_message.is_none());
    }

    #[test]
    fn print_media_requires_present_status_and_matching_nonzero_width() {
        let mut packet = [0; STATUS_PACKET_SIZE];
        packet[10] = TARGET.media_width_mm;
        packet[11] = 0x01; // Laminated tape
        let mut status = PrinterStatus::from_bytes(&packet).unwrap();
        assert!(validate_print_media(Some(&status), TARGET.media_width_mm).is_ok());
        assert!(validate_print_media(Some(&status), 24).is_err());
        assert!(validate_print_media(None, TARGET.media_width_mm).is_err());
        status.media_type = 0;
        assert!(validate_print_media(Some(&status), TARGET.media_width_mm).is_err());
        status.media_type = 0x01;
        status.media_width = 0;
        assert!(validate_print_media(Some(&status), 0).is_err());
    }

    #[test]
    fn auto_cut_chains_intermediate_copies_and_ejects_only_the_last_label() {
        let info = find_device(TARGET.vid, TARGET.pid).unwrap();
        let line = vec![0xffu8; 16];

        // Even if a caller passes precut=false alongside chain_print=false, auto-cut is active.
        for precut_arg in [false, true] {
            // Single-label batch: hardware auto-cut enabled and finalizes with eject (0x1A).
            let (single_chain, single_precut) = batch_job_flags(1, 1, false, precut_arg);
            assert!(!single_chain);
            assert!(single_precut);

            // Multi-copy batch: intermediate copies use form-feed (0x0C) with auto-cut
            // enabled so each copy cuts cleanly without ejecting/cutting a blank 15mm strip.
            for (current, expected_chain, expected_final) in
                [(1, true, 0x0Cu8), (2, true, 0x0Cu8), (3, false, 0x1Au8)]
            {
                let (job_chain, job_precut) = batch_job_flags(current, 3, false, precut_arg);
                assert_eq!(job_chain, expected_chain);
                assert!(job_precut);

                let opts = ptouch_core::protocol::JobOptions {
                    media_width: TARGET.media_width_mm,
                    chain_print: job_chain,
                    precut: job_precut,
                    quality: PrintQuality::Standard,
                };
                let job = ptouch_core::protocol::build_print_job(
                    std::slice::from_ref(&line),
                    info.flags,
                    &opts,
                );
                assert!(job.contains(&vec![0x1B, 0x69, 0x4D, 0x40]));
                assert_eq!(job.last(), Some(&vec![expected_final]));
            }
        }

        // Chain print suppresses eject/cut on every label (including the last); precut remains opt-in.
        for current in 1..=3 {
            let (chain_no_precut, precut_off) = batch_job_flags(current, 3, true, false);
            assert!(chain_no_precut);
            assert!(!precut_off);
            let opts_chain = ptouch_core::protocol::JobOptions {
                media_width: TARGET.media_width_mm,
                chain_print: chain_no_precut,
                precut: precut_off,
                quality: PrintQuality::Standard,
            };
            let job_chain = ptouch_core::protocol::build_print_job(
                std::slice::from_ref(&line),
                info.flags,
                &opts_chain,
            );
            assert!(!job_chain.contains(&vec![0x1B, 0x69, 0x4D, 0x40]));
            assert_eq!(job_chain.last(), Some(&vec![0x0C]));

            let (chain_with_precut, precut_on) = batch_job_flags(current, 3, true, true);
            assert!(chain_with_precut);
            assert!(precut_on);
        }
    }
}
