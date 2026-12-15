use pcap_file::DataLink;
use pcap_file::pcap::{PcapHeader, PcapPacket, PcapReader, PcapWriter};

use std::error::Error;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::time::Duration;

// ============================================================
// PCAP Reader
// ============================================================

// Extracts packet arrival timestamps in microseconds.
pub fn read_timestamps_from_file(path: &Path) -> Result<Vec<u64>, Box<dyn Error>> {
    let file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;

    read_timestamps(BufReader::new(file))
}

// Extracts timestamps from a PCAP reader.
pub fn read_timestamps(source: impl Read) -> Result<Vec<u64>, Box<dyn Error>> {
    let mut reader = PcapReader::new(source)?;

    std::iter::from_fn(|| {
        reader.next_packet().map(|packet| {
            let timestamp = packet?.timestamp.as_micros();

            Ok(u64::try_from(timestamp)?)
        })
    })
    .collect()
}

// ============================================================
// Synthetic PCAP Writer
// ============================================================

// Validates timestamps before writing a synthetic capture.
fn validate_timestamps(timestamps: &[u64]) -> Result<(), Box<dyn Error>> {
    if timestamps.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err("Timestamps must be ordered".into());
    }

    if timestamps
        .iter()
        .any(|&timestamp| timestamp / 1_000_000 > u32::MAX as u64)
    {
        return Err("Timestamp exceeds PCAP range".into());
    }

    Ok(())
}

// Writes synthetic timestamps to a PCAP destination.
pub fn write_synthetic_pcap(
    destination: impl Write,
    timestamps: &[u64],
) -> Result<(), Box<dyn Error>> {
    validate_timestamps(timestamps)?;

    // Uses a private link type for synthetic records.
    let header = PcapHeader {
        datalink: DataLink::from(147u32),
        ..PcapHeader::default()
    };

    let mut writer = PcapWriter::with_header(destination, header)?;

    // Placeholder data, not actual network packets.
    let payload = [0u8; 64];

    timestamps
        .iter()
        .try_for_each(|&timestamp| -> Result<(), Box<dyn Error>> {
            let packet = PcapPacket::new(
                Duration::from_micros(timestamp),
                payload.len() as u32,
                &payload,
            );

            writer.write_packet(&packet)?;

            Ok(())
        })?;

    writer.into_writer().flush()?;

    Ok(())
}

// Exports synthetic timestamps to a PCAP file.
pub fn write_synthetic_pcap_to_file(path: &Path, timestamps: &[u64]) -> Result<(), Box<dyn Error>> {
    validate_timestamps(timestamps)?;

    let file = File::create(path)?;

    write_synthetic_pcap(BufWriter::new(file), timestamps)
}

// ============================================================
// Padded Synthetic PCAP Writer
// ============================================================

// Preserves original synthetic records when exporting padded traffic.
pub fn write_padded_synthetic_pcap(
    source: impl Read,
    destination: impl Write,
    scheduled_originals: &[u64],
    padded_timestamps: &[u64],
) -> Result<(), Box<dyn Error>> {
    validate_timestamps(scheduled_originals)?;
    validate_timestamps(padded_timestamps)?;

    let mut reader = PcapReader::new(source)?;

    let header = reader.header();

    // Accepts only the private synthetic link type.
    if header.datalink != DataLink::from(147u32) {
        return Err("Expected a synthetic PCAP".into());
    }

    let mut originals = Vec::new();

    while let Some(packet) = reader.next_packet() {
        originals.push(packet?.into_owned());
    }

    if originals.len() != scheduled_originals.len() {
        return Err("Invalid original packet count".into());
    }

    // Updates original timestamps without changing packet contents.
    for (packet, &timestamp) in originals.iter_mut().zip(scheduled_originals) {
        let scheduled = Duration::from_micros(timestamp);

        if scheduled < packet.timestamp {
            return Err("Cannot transmit a packet before arrival".into());
        }

        packet.timestamp = scheduled;
    }

    let mut originals = originals.into_iter().peekable();

    let mut records = Vec::new();

    let dummy_payload = [0u8; 64];

    for &timestamp in padded_timestamps {
        let time = Duration::from_micros(timestamp);

        match originals.peek() {
            Some(packet) if packet.timestamp == time => {
                records.push(originals.next().unwrap());
            }

            _ => {
                records.push(PcapPacket::new_owned(time, 64, dummy_payload.to_vec()));
            }
        }
    }

    // Rejects schedules that omit original packets.
    if originals.peek().is_some() {
        return Err("Original packets missing from schedule".into());
    }

    let mut writer = PcapWriter::with_header(destination, header)?;

    records
        .iter()
        .try_for_each(|packet| writer.write_packet(packet).map(|_| ()))?;

    writer.into_writer().flush()?;

    Ok(())
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    // --------------------------------------------------------
    // PCAP Reader Tests
    // --------------------------------------------------------

    #[test]
    fn test_read_timestamps() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let mut writer = PcapWriter::new(Vec::new()).unwrap();

        timestamps.iter().for_each(|&timestamp| {
            let packet = PcapPacket::new(Duration::from_micros(timestamp), 64, &[0u8; 64]);

            writer.write_packet(&packet).unwrap();
        });

        let data = writer.into_writer();

        assert_eq!(
            read_timestamps(data.as_slice()).unwrap(),
            timestamps.to_vec()
        );
    }

    #[test]
    fn test_invalid_pcap() {
        let data = [0u8; 10];

        assert!(read_timestamps(data.as_slice()).is_err());
    }

    #[test]
    fn test_empty_pcap() {
        let writer = PcapWriter::new(Vec::new()).unwrap();

        let data = writer.into_writer();

        assert!(read_timestamps(data.as_slice()).unwrap().is_empty());
    }

    // --------------------------------------------------------
    // Synthetic PCAP Writer Tests
    // --------------------------------------------------------

    #[test]
    fn test_write_synthetic_pcap() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let mut data = Vec::new();

        write_synthetic_pcap(&mut data, &timestamps).unwrap();

        assert_eq!(
            read_timestamps(data.as_slice()).unwrap(),
            timestamps.to_vec()
        );
    }

    #[test]
    fn test_write_empty_pcap() {
        let mut data = Vec::new();

        write_synthetic_pcap(&mut data, &[]).unwrap();

        assert!(read_timestamps(data.as_slice()).unwrap().is_empty());
    }

    #[test]
    fn test_write_unordered_timestamps() {
        let mut data = Vec::new();

        assert!(write_synthetic_pcap(&mut data, &[100, 50]).is_err());

        assert!(data.is_empty());
    }

    #[test]
    fn test_write_simultaneous_packets() {
        let timestamps = [0, 0, 5_000, 5_000];

        let mut data = Vec::new();

        write_synthetic_pcap(&mut data, &timestamps).unwrap();

        assert_eq!(
            read_timestamps(data.as_slice()).unwrap(),
            timestamps.to_vec()
        );
    }

    #[test]
    fn test_write_timestamp_overflow() {
        let mut data = Vec::new();

        assert!(write_synthetic_pcap(&mut data, &[u64::MAX]).is_err());
    }

    #[test]
    fn test_write_pcap_to_file() {
        let path = std::env::temp_dir().join(format!("synthetic-pcap-{}.pcap", std::process::id()));

        let timestamps = [0, 30_000, 60_000];

        write_synthetic_pcap_to_file(&path, &timestamps).unwrap();

        assert_eq!(
            read_timestamps_from_file(&path).unwrap(),
            timestamps.to_vec()
        );

        std::fs::remove_file(path).unwrap();
    }

    // --------------------------------------------------------
    // Padded Synthetic PCAP Writer Tests
    // --------------------------------------------------------

    // Creates a synthetic capture with distinct packet contents.
    fn create_test_capture() -> Vec<u8> {
        let header = PcapHeader {
            datalink: DataLink::from(147u32),
            ..PcapHeader::default()
        };

        let mut writer = PcapWriter::with_header(Vec::new(), header).unwrap();

        let packets = [(0, [1u8; 64]), (20_000, [2u8; 64]), (70_000, [3u8; 64])];

        packets.iter().for_each(|(timestamp, payload)| {
            let packet = PcapPacket::new(Duration::from_micros(*timestamp), 64, payload);

            writer.write_packet(&packet).unwrap();
        });

        writer.into_writer()
    }

    #[test]
    fn test_preserve_original_payloads() {
        let source = create_test_capture();

        let mut output = Vec::new();

        write_padded_synthetic_pcap(
            source.as_slice(),
            &mut output,
            &[0, 30_000, 90_000],
            &[0, 30_000, 60_000, 90_000],
        )
        .unwrap();

        let mut reader = PcapReader::new(output.as_slice()).unwrap();

        let mut payloads = Vec::new();

        while let Some(packet) = reader.next_packet() {
            payloads.push(packet.unwrap().data[0]);
        }

        assert_eq!(payloads, vec![1, 2, 0, 3]);

        assert_eq!(
            read_timestamps(output.as_slice()).unwrap(),
            vec![0, 30_000, 60_000, 90_000]
        );
    }

    #[test]
    fn test_reject_missing_original_packets() {
        let source = create_test_capture();

        let mut output = Vec::new();

        assert!(
            write_padded_synthetic_pcap(
                source.as_slice(),
                &mut output,
                &[0, 30_000, 90_000],
                &[0, 30_000, 60_000],
            )
            .is_err()
        );

        assert!(output.is_empty());
    }

    #[test]
    fn test_reject_early_transmission() {
        let source = create_test_capture();

        let mut output = Vec::new();

        assert!(
            write_padded_synthetic_pcap(
                source.as_slice(),
                &mut output,
                &[0, 10_000, 70_000],
                &[0, 10_000, 70_000],
            )
            .is_err()
        );
    }
}
