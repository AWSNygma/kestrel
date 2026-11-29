//! Battery health and charge state from the AppleSmartBattery IOKit service.

use super::iokit;
use super::types::Battery;

/// Read the AppleSmartBattery service. Returns `None` if there is no battery
/// or its properties can't be read.
pub fn sample() -> Option<Battery> {
    let svc = iokit::services("AppleSmartBattery").into_iter().next()?;
    let props = svc.properties()?;
    let i = |k: &str| props.get(k).and_then(|v| v.as_i64());
    let b = |k: &str| props.get(k).and_then(|v| v.as_bool()).unwrap_or(false);

    let design = i("DesignCapacity").unwrap_or(0).max(0) as u32;
    // On Apple Silicon MaxCapacity/CurrentCapacity are percentages; the raw
    // mAh values live in AppleRaw*.
    let raw_max = i("AppleRawMaxCapacity")
        .or(i("NominalChargeCapacity"))
        .unwrap_or(0)
        .max(0) as u32;
    let raw_cur = i("AppleRawCurrentCapacity").unwrap_or(0).max(0) as u32;
    let cur_pct = i("CurrentCapacity").unwrap_or(0) as f32;
    let max_val = i("MaxCapacity").unwrap_or(100).max(1) as f32;
    let percent = cur_pct / max_val * 100.0;
    let health_cap = i("NominalChargeCapacity")
        .map(|v| v as u32)
        .unwrap_or(raw_max);
    let health_pct = if design > 0 {
        health_cap as f32 / design as f32 * 100.0
    } else {
        0.0
    };

    let voltage_v = i("Voltage").unwrap_or(0) as f32 / 1000.0;
    let amperage_a = i("InstantAmperage").or(i("Amperage")).unwrap_or(0) as f32 / 1000.0;
    let minutes = |v: Option<i64>| v.filter(|&m| m > 0 && m < 65535).map(|m| m as u32);
    let adapter = props.get("AdapterDetails");

    Some(Battery {
        percent: percent.clamp(0.0, 100.0),
        charging: b("IsCharging"),
        external: b("ExternalConnected"),
        fully_charged: b("FullyCharged"),
        cycle_count: i("CycleCount").unwrap_or(0).max(0) as u32,
        design_capacity_mah: design,
        max_capacity_mah: raw_max,
        current_capacity_mah: raw_cur,
        health_pct,
        temperature_c: i("Temperature").unwrap_or(0) as f32 / 100.0,
        voltage_v,
        amperage_a,
        power_w: voltage_v * amperage_a,
        time_to_empty_min: minutes(i("AvgTimeToEmpty")),
        time_to_full_min: minutes(i("AvgTimeToFull")),
        adapter_watts: adapter
            .and_then(|a| a.get("Watts"))
            .and_then(|v| v.as_u64())
            .map(|w| w as u32),
        adapter_name: adapter
            .and_then(|a| a.get("Name").or_else(|| a.get("Description")))
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}
