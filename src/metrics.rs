use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Once;
use std::thread;

/// Global atomic store for real-time CPU speed limit from pmset thermlog stream
static CPU_SPEED_LIMIT: AtomicI32 = AtomicI32::new(100);
static START_LISTENER_ONCE: Once = Once::new();

#[derive(Debug, Clone, PartialEq)]
pub struct ThermalMetrics {
    pub cpu_thermal_level: f64,
    pub gpu_thermal_level: f64,
    pub fan_speed: f64,
    pub cpu_die_temp: f64,
    pub gpu_die_temp: f64,
    pub cpu_speed_limit: i32,
    pub has_error: bool,
    pub error_message: Option<String>,
}

impl Default for ThermalMetrics {
    fn default() -> Self {
        Self {
            cpu_thermal_level: 0.0,
            gpu_thermal_level: 0.0,
            fan_speed: 0.0,
            cpu_die_temp: 0.0,
            gpu_die_temp: 0.0,
            cpu_speed_limit: 100,
            has_error: false,
            error_message: None,
        }
    }
}

impl ThermalMetrics {
    /// Evaluate whether red-dot alert condition is active.
    /// Returns true if:
    /// - CPU Thermal level > 110
    /// - GPU Thermal level > 100
    /// - CPU_Speed_Limit < 100
    /// (Fan speed, CPU die temp, and GPU die temp do NOT trigger the red-dot criteria)
    pub fn is_alert_condition(&self) -> bool {
        self.cpu_thermal_level > 110.0
            || self.gpu_thermal_level > 100.0
            || self.cpu_speed_limit < 100
    }

    /// Collect thermal metrics from powermetrics and live pmset stream
    pub fn collect() -> Self {
        ensure_thermlog_listener_started();

        let mut metrics = Self::default();
        metrics.cpu_speed_limit = CPU_SPEED_LIMIT.load(Ordering::Relaxed);

        // Run powermetrics for 1 sample (100ms sampling window)
        let pm_output = Command::new("powermetrics")
            .args(["--samplers", "smc", "-n", "1", "-i", "100"])
            .output();

        match pm_output {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);

                if !output.status.success() || stdout.trim().is_empty() {
                    metrics.has_error = true;
                    metrics.error_message = Some(if stderr.contains("Permission denied") || stderr.contains("root") {
                        "Root permissions required (run with sudo)".to_string()
                    } else if !stderr.trim().is_empty() {
                        stderr.trim().to_string()
                    } else {
                        "Failed to read powermetrics output".to_string()
                    });
                } else {
                    metrics.parse_powermetrics_stdout(&stdout);
                }
            }
            Err(e) => {
                metrics.has_error = true;
                metrics.error_message = Some(format!("Failed to execute powermetrics: {}", e));
            }
        }

        metrics
    }

    /// Parse powermetrics output string
    pub fn parse_powermetrics_stdout(&mut self, text: &str) {
        for line in text.lines() {
            let line_trim = line.trim();

            if line_trim.starts_with("CPU Thermal level:") {
                if let Some(val_str) = line_trim.split(':').nth(1) {
                    if let Some(val) = extract_first_number(val_str) {
                        self.cpu_thermal_level = val;
                    }
                }
            } else if line_trim.starts_with("GPU Thermal level:") {
                if let Some(val_str) = line_trim.split(':').nth(1) {
                    if let Some(val) = extract_first_number(val_str) {
                        self.gpu_thermal_level = val;
                    }
                }
            } else if line_trim.starts_with("Fan:") {
                if let Some(val_str) = line_trim.split(':').nth(1) {
                    if let Some(val) = extract_first_number(val_str) {
                        self.fan_speed = val;
                    }
                }
            } else if line_trim.starts_with("CPU die temperature:") {
                if let Some(val_str) = line_trim.split(':').nth(1) {
                    if let Some(val) = extract_first_number(val_str) {
                        self.cpu_die_temp = val;
                    }
                }
            } else if line_trim.starts_with("GPU die temperature:") {
                if let Some(val_str) = line_trim.split(':').nth(1) {
                    if let Some(val) = extract_first_number(val_str) {
                        self.gpu_die_temp = val;
                    }
                }
            }
        }
    }

    /// Parse pmset -g thermlog output string (used in unit tests / manual stream parsing)
    #[allow(dead_code)]
    pub fn parse_thermlog_stdout(&mut self, text: &str) {
        for line in text.lines().rev() {
            if line.contains("CPU_Speed_Limit") {
                if let Some(val_str) = line.split('=').nth(1) {
                    if let Some(val) = extract_first_number(val_str) {
                        self.cpu_speed_limit = val as i32;
                        break;
                    }
                }
            }
        }
    }
}

/// Spawns a background thread to continuously stream `pmset -g thermlog`
/// and update `CPU_SPEED_LIMIT` whenever new events arrive.
fn ensure_thermlog_listener_started() {
    START_LISTENER_ONCE.call_once(|| {
        thread::spawn(|| loop {
            let mut child = match Command::new("pmset")
                .args(["-g", "thermlog"])
                .stdout(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(_) => {
                    thread::sleep(std::time::Duration::from_secs(5));
                    continue;
                }
            };

            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line_result in reader.lines() {
                    if let Ok(line) = line_result {
                        if line.contains("CPU_Speed_Limit") {
                            if let Some(val_str) = line.split('=').nth(1) {
                                if let Some(val) = extract_first_number(val_str) {
                                    CPU_SPEED_LIMIT.store(val as i32, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                }
            }

            let _ = child.wait();
            thread::sleep(std::time::Duration::from_secs(2));
        });
    });
}

/// Helper function to extract the first floating point or integer number from a string chunk
fn extract_first_number(s: &str) -> Option<f64> {
    let cleaned = s.replace("***", "");
    let token = cleaned
        .split_whitespace()
        .find(|t| t.parse::<f64>().is_ok())?;
    token.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_powermetrics_output() {
        let sample = r#"
*** Sampled system activity (Sat Aug  1 00:40:51 2026 -0400) (100.00ms elapsed) ***

SMC sensors:
CPU Thermal level: 87 ***
GPU Thermal level: 41 ***
IO Thermal level: 41
Fan: 5322.45 rpm ***
CPU die temperature: 58.27 C 
GPU die temperature: 45.00 C
CPU Plimit: 0.00
GPU Plimit (Int): 0.00 
GPU2 Plimit (Ext1): 0.00 
"#;

        let mut metrics = ThermalMetrics::default();
        metrics.parse_powermetrics_stdout(sample);

        assert_eq!(metrics.cpu_thermal_level, 87.0);
        assert_eq!(metrics.gpu_thermal_level, 41.0);
        assert_eq!(metrics.fan_speed, 5322.45);
        assert_eq!(metrics.cpu_die_temp, 58.27);
        assert_eq!(metrics.gpu_die_temp, 45.00);
        assert!(!metrics.is_alert_condition());
    }

    #[test]
    fn test_parse_thermlog_output() {
        let sample = r#"
2026-08-01 00:40:51 -0400 CPU Power notify
	CPU_Scheduler_Limit 	= 100
	CPU_Available_CPUs 	= 16
	CPU_Speed_Limit 	= 85 ***
"#;

        let mut metrics = ThermalMetrics::default();
        metrics.parse_thermlog_stdout(sample);

        assert_eq!(metrics.cpu_speed_limit, 85);
        assert!(metrics.is_alert_condition()); // Throttled < 100 triggers alert
    }

    #[test]
    fn test_alert_conditions() {
        let mut metrics = ThermalMetrics::default();
        assert!(!metrics.is_alert_condition()); // Normal

        // CPU thermal level 105 <= 110 (normal)
        metrics.cpu_thermal_level = 105.0;
        assert!(!metrics.is_alert_condition());

        // CPU thermal level > 110 (alert)
        metrics.cpu_thermal_level = 111.0;
        assert!(metrics.is_alert_condition());
        metrics.cpu_thermal_level = 87.0;

        // GPU thermal level > 100
        metrics.gpu_thermal_level = 105.0;
        assert!(metrics.is_alert_condition());
        metrics.gpu_thermal_level = 41.0;

        // Fan speed high does NOT trigger alert on their own
        metrics.fan_speed = 6500.0;
        assert!(!metrics.is_alert_condition());
        metrics.fan_speed = 5300.0;

        // Die temps high do NOT trigger alert on their own
        metrics.cpu_die_temp = 95.0;
        metrics.gpu_die_temp = 90.0;
        assert!(!metrics.is_alert_condition());

        // Throttled CPU speed limit < 100
        metrics.cpu_speed_limit = 90;
        assert!(metrics.is_alert_condition());
    }
}
