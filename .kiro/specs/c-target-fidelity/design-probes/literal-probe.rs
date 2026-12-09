fn normalized_float(literal: &str) -> String {
    let cleaned = literal.replace('_', "");
    cleaned
        .strip_suffix("f32")
        .or_else(|| cleaned.strip_suffix("f64"))
        .unwrap_or(&cleaned)
        .to_owned()
}

fn main() {
    let source = "1.000_000_059_604_644_8f32";
    let normalized = normalized_float(source);
    let direct = normalized.parse::<f32>().unwrap();
    let twice = normalized.parse::<f64>().unwrap() as f32;
    assert_eq!(direct.to_bits(), 0x3f800001);
    assert_eq!(twice.to_bits(), 0x3f800000);
    assert_eq!(normalized_float("1.000_000_059_604_644_775_390_625f32").parse::<f32>().unwrap().to_bits(), 0x3f800000);
    assert_eq!(normalized_float("2.6f64").parse::<f64>().unwrap().to_bits(), 0x4004cccccccccccd);
    println!("direct={:08x} double_round={:08x} normalized={normalized}", direct.to_bits(), twice.to_bits());
}
