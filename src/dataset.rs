use crate::pcap::read_timestamps_from_file;
use crate::traffic::calculate_ipats;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

// IPATs observed at both ends of one captured session.
pub struct CapturedFlow {
    pub session: String,
    pub client: Vec<u64>,
    pub exit: Vec<u64>,
}

// Loads every session directory containing client.pcap and exit.pcap,
// in name order, and converts both traces into IPATs.
pub fn load_captured_flows(dir: &Path) -> Result<Vec<CapturedFlow>, Box<dyn Error>> {
    let mut sessions: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {}", dir.display(), e))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;

    sessions.retain(|path| path.join("client.pcap").is_file() && path.join("exit.pcap").is_file());
    sessions.sort();

    if sessions.is_empty() {
        return Err(format!(
            "No session with client.pcap and exit.pcap in {}",
            dir.display()
        )
        .into());
    }

    sessions
        .iter()
        .map(|path| {
            let client = calculate_ipats(&read_timestamps_from_file(&path.join("client.pcap"))?)?;
            let exit = calculate_ipats(&read_timestamps_from_file(&path.join("exit.pcap"))?)?;

            Ok(CapturedFlow {
                session: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                client,
                exit,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcap_file::pcap::{PcapPacket, PcapWriter};
    use std::time::Duration;

    fn write_pcap(path: &Path, timestamps: &[u64]) {
        let mut writer = PcapWriter::new(fs::File::create(path).unwrap()).unwrap();

        timestamps.iter().for_each(|&timestamp| {
            let packet = PcapPacket::new(Duration::from_micros(timestamp), 64, &[0u8; 64]);

            writer.write_packet(&packet).unwrap();
        });
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_load_captured_flows() {
        let dir = temp_dir("captured-flows");

        for (session, offset) in [("session-02", 500), ("session-01", 0)] {
            fs::create_dir(dir.join(session)).unwrap();
            write_pcap(
                &dir.join(session).join("client.pcap"),
                &[offset, offset + 10, offset + 30],
            );
            write_pcap(
                &dir.join(session).join("exit.pcap"),
                &[offset + 5, offset + 20],
            );
        }

        // Directories without both traces are ignored.
        fs::create_dir(dir.join("incomplete")).unwrap();
        write_pcap(&dir.join("incomplete").join("client.pcap"), &[0, 1]);

        let flows = load_captured_flows(&dir).unwrap();

        assert_eq!(flows.len(), 2);
        assert_eq!(flows[0].session, "session-01");
        assert_eq!(flows[0].client, vec![10, 20]);
        assert_eq!(flows[0].exit, vec![15]);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_empty_dataset() {
        let dir = temp_dir("empty-flows");

        assert!(load_captured_flows(&dir).is_err());

        fs::remove_dir_all(&dir).unwrap();
    }
}
