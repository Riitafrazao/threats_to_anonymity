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

        assert!(write_synthetic_pcap(&mut data, &[100, 50],).is_err());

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

        assert!(write_synthetic_pcap(&mut data, &[u64::MAX],).is_err());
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
}
