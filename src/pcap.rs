use pcap_file::pcap::PcapReader;
use std::error::Error;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

// Extracts packet arrival timestamps in microseconds from a PCAP file.
pub fn read_timestamps_from_file(path: &Path) -> Result<Vec<u64>, Box<dyn Error>> {
    let file = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;

    read_timestamps(BufReader::new(file))
}

// Extracts packet arrival timestamps in microseconds from a PCAP.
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

#[cfg(test)]
mod tests {
    use super::*;
    use pcap_file::pcap::{PcapPacket, PcapWriter};
    use std::time::Duration;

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
}
