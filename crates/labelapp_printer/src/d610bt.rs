//! PT-D610BT standard-resolution USB jobs. Command order and status sequence
//! follow the Print SDK captures at https://github.com/Kunkles/brother-ptouch-printer-use

use ptouch_core::device::BROTHER_VENDOR_ID;
use ptouch_core::status::STATUS_PACKET_SIZE;
use ptouch_core::{
    DeviceFlags, DeviceInfo, PrintOutcome, PrintQuality, PrinterStatus, PtouchDevice, PtouchError,
    Result, protocol,
};
use std::time::{Duration, Instant};

const FEED_DOTS: u16 = 14; // 2 mm on each end at 180 dpi
const HEAD_BYTES: usize = 16;

pub(super) fn matches(info: &DeviceInfo) -> bool {
    (info.vid, info.pid) == (BROTHER_VENDOR_ID, 0x20e1)
}

pub(super) fn print(
    dev: &PtouchDevice,
    lines: &[Vec<u8>],
    width: u8,
    first: bool,
    chain: bool,
    precut: bool,
) -> Result<PrintOutcome> {
    let job = encode(lines, width, first, chain, precut)?;
    for chunk in job.chunks(4096) {
        dev.send(chunk)?;
    }
    wait_for_completion(|buf| dev.receive(buf))?;
    // A cleanup error cannot undo a confirmed print.
    if !chain && let Err(err) = dev.send(&[0x1b, 0x69, 0x61, 0xff]) {
        log::warn!("PT-D610BT could not leave raster mode: {err}");
    }
    Ok(PrintOutcome::Completed)
}

fn encode(lines: &[Vec<u8>], width: u8, first: bool, chain: bool, precut: bool) -> Result<Vec<u8>> {
    if lines.is_empty() || lines.iter().any(|line| line.len() != HEAD_BYTES) {
        return Err(PtouchError::UnsupportedRaster(
            "PT-D610BT requires 128-dot raster columns".into(),
        ));
    }

    // Let the hardware supply the first 2 mm of each blank margin. Never
    // remove ink (including a border) or send an empty page.
    let mut lines = lines;
    for _ in 0..FEED_DOTS {
        if lines.len() > 1 && protocol::rasterline_is_blank(&lines[0]) {
            lines = &lines[1..];
        }
        if lines.len() > 1 && protocol::rasterline_is_blank(&lines[lines.len() - 1]) {
            lines = &lines[..lines.len() - 1];
        }
    }

    let mut job = Vec::with_capacity(256 + lines.len() * 20);
    if first {
        // The worker has already probed the cassette. Switch modes before
        // initializing the raster session, once for the whole chain.
        job.resize(200, 0);
        job.extend(protocol::cmd_raster_start(DeviceFlags::P700_INIT));
        job.extend([0x1b, 0x40]);
        job.extend(protocol::cmd_auto_status_notification(true));
    }
    // ESC i z: check width, allow recovery, normal tape, last-page marker.
    job.extend([0x1b, 0x69, 0x7a, 0x84, 0x01, width, 0]);
    job.extend((lines.len() as u32).to_le_bytes());
    job.extend([0x02, 0]);
    job.extend(protocol::cmd_advanced_mode(
        PrintQuality::Standard,
        false,
        !chain,
        false,
    ));
    job.extend(protocol::cmd_precut(precut));
    if precut {
        job.extend([0x1b, 0x69, 0x41, 1]); // Cut every label.
    }
    job.extend(protocol::cmd_page_flags(FEED_DOTS));
    job.extend(protocol::cmd_enable_packbits());
    for line in lines {
        // Transfer blanks too. The generic D460BT path sends Z while
        // compression is disabled, which can lose spacing between glyphs.
        job.extend(protocol::cmd_send_raster_packbits(line));
    }
    job.push(0x1a); // ESC i K controls chaining on this model.
    Ok(job)
}

fn wait_for_completion(mut receive: impl FnMut(&mut [u8]) -> Result<usize>) -> Result<()> {
    let start = Instant::now();
    let mut packet = [0; STATUS_PACKET_SIZE];
    let mut used = 0;
    let mut printing = false;
    let mut completed = false;
    // Completion precedes the cut. Wait for the subsequent ready phase
    // before sending the next label or letting the worker refresh status.
    while start.elapsed() < Duration::from_secs(120) {
        match receive(&mut packet[used..]) {
            Ok(0) => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Ok(n) => used += n,
            Err(PtouchError::Timeout) => continue,
            Err(err) => return Err(err),
        }
        if used < packet.len() {
            continue;
        }
        used = 0;
        let status = PrinterStatus::from_bytes(&packet).unwrap();
        if packet[..2] != [0x80, 0x20] || status.model_code != 0x7c {
            return Err(PtouchError::StatusError("Invalid PT-D610BT status".into()));
        }
        if status.has_error() {
            return Err(PtouchError::StatusError(status.error_description()));
        }
        match status.status_type {
            0x06 if status.phase_type == 1 => printing = true,
            0x01 if printing => completed = true,
            0x02 => return Err(PtouchError::StatusError("Printer reported an error".into())),
            0x04 => return Err(PtouchError::StatusError("Printer turned off".into())),
            _ if completed && status.is_waiting_to_receive() => return Ok(()),
            _ => {}
        }
    }
    Err(PtouchError::CompletionUnknown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch_job_flags;
    use ptouch_core::device::find_device;

    #[test]
    fn only_d610bt_uses_this_stream() {
        for (pid, expected) in [(0x20e1, true), (0x20e0, false), (0x224a, false)] {
            assert_eq!(
                matches(find_device(BROTHER_VENDOR_ID, pid).unwrap()),
                expected
            );
        }
    }

    #[test]
    fn auto_cut_sends_small_margins_and_preserves_blank_columns_between_glyphs() {
        let mut lines = vec![vec![0; 16]; 31];
        lines[14][3] = 0x04;
        lines[16][12] = 0x20;
        let job = encode(&lines, 12, true, false, true).unwrap();
        assert_eq!(&job[..200], &[0; 200]);
        assert_eq!(
            &job[200..242],
            &[
                0x1b, 0x69, 0x61, 1, 0x1b, 0x40, 0x1b, 0x69, 0x21, 0, 0x1b, 0x69, 0x7a, 0x84, 1,
                12, 0, 3, 0, 0, 0, 2, 0, 0x1b, 0x69, 0x4b, 8, 0x1b, 0x69, 0x4d, 0x40, 0x1b, 0x69,
                0x41, 1, 0x1b, 0x69, 0x64, 14, 0, 0x4d, 2,
            ]
        );
        let (columns, end) = job[242..].as_chunks::<20>();
        assert_eq!(columns.len(), 3);
        for (i, column) in columns.iter().enumerate() {
            assert_eq!(&column[..4], &[0x47, 17, 0, 15]);
            assert_eq!(&column[4..], lines[14 + i]);
        }
        assert_eq!(end, &[0x1a]);
    }

    #[test]
    fn copies_chain_until_last_and_respect_opt_in_precut() {
        for (idx, manual_chain, precut, mode, cut) in [
            (1, false, false, 0, 0x40),
            (2, false, false, 8, 0x40),
            (2, true, false, 0, 0),
            (2, true, true, 0, 0x40),
        ] {
            let (chain, precut) = batch_job_flags(idx, 2, manual_chain, precut);
            let job = encode(&[vec![0xff; 16]], 18, idx == 1, chain, precut).unwrap();
            let page = if idx == 1 { &job[210..] } else { &job[..] };
            assert_eq!(&page[..3], &[0x1b, 0x69, 0x7a]);
            assert_eq!(
                &page[13..21],
                &[0x1b, 0x69, 0x4b, mode, 0x1b, 0x69, 0x4d, cut]
            );
            assert_eq!(page[21..].starts_with(&[0x1b, 0x69, 0x41, 1]), cut != 0);
            assert_eq!(&page[page.len() - 17..page.len() - 1], &[0xff; 16]);
            assert_eq!(page.last(), Some(&0x1a));
        }
    }

    fn status(kind: u8, phase: u8) -> [u8; 32] {
        let mut packet = [0; 32];
        packet[..5].copy_from_slice(&[0x80, 0x20, 0x42, 0x30, 0x7c]);
        packet[18] = kind;
        packet[19] = phase;
        packet
    }

    #[test]
    fn waits_for_print_then_completion_then_ready_even_with_split_packets() {
        let bytes = [
            status(1, 0),
            status(6, 0), // stale
            status(6, 1),
            status(6, 0),
            status(1, 0),
            status(6, 0),
        ]
        .concat();
        let mut rest = bytes.as_slice();
        wait_for_completion(|buf| {
            let n = 7.min(buf.len());
            buf[..n].copy_from_slice(&rest[..n]);
            rest = &rest[n..];
            Ok(n)
        })
        .unwrap();
        assert!(rest.is_empty());
    }

    #[test]
    fn propagates_errors_after_printing_before_the_cutter_is_ready() {
        let mut packets = [status(6, 1), status(1, 0), status(2, 0)].into_iter();
        let result = wait_for_completion(|buf| {
            buf.copy_from_slice(&packets.next().unwrap());
            Ok(32)
        });
        assert!(matches!(result, Err(PtouchError::StatusError(_))));
        assert!(matches!(
            wait_for_completion(|_| Err(PtouchError::Cancelled)),
            Err(PtouchError::Cancelled)
        ));
    }
}
