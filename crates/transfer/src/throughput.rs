//! Durchsatz einer Übertragung: wie viele Chunk-Bytes in welcher Zeit.
use std::fmt;
use std::time::Duration;

const MIB: f64 = 1024.0 * 1024.0;

/// Ergebnis einer Messung wird mit Event::Finished an CLI und App gemeldet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Throughput {
    pub bytes: u64,
    pub elapsed: Duration,
}

impl Throughput {
    /// MiB pro Sekunde; bei 0 Sekunden (leere Datei) 0.
    pub fn mib_per_sec(&self) -> f64 {
        let secs = self.elapsed.as_secs_f64();
        if secs == 0.0 {
            return 0.0;
        }
        self.bytes as f64 / MIB / secs
    }
}

impl fmt::Display for Throughput {
    /// Text für CLI und App, z. B. 2.5 MiB in 0.31 s (8.1 MiB/s).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.1} MiB in {:.2} s ({:.1} MiB/s)",
            self.bytes as f64 / MIB,
            self.elapsed.as_secs_f64(),
            self.mib_per_sec()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// 2 MiB in 1 s sind 2 MiB/s, 0 Sekunden geben 0
    fn mib_per_sec_and_zero_time() {
        let two_mib = Throughput {
            bytes: 2 * 1024 * 1024,
            elapsed: Duration::from_secs(1),
        };
        assert_eq!(two_mib.mib_per_sec(), 2.0);

        let empty = Throughput {
            bytes: 0,
            elapsed: Duration::ZERO,
        };
        assert_eq!(empty.mib_per_sec(), 0.0);
    }
}
