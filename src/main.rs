mod sys;

fn main() {
    let h = sys::CollectorHandle::spawn(sys::Options { interval_ms: 1000, per_process_net: true, sensors: true });
    let mut n = 0;
    while let Ok(m) = h.rx.recv() {
        if let sys::CollectorMsg::Snapshot(s) = m {
            n += 1;
            if n == 3 {
                println!("{}", serde_json::to_string_pretty(&*s).unwrap());
                break;
            }
        }
    }
}
