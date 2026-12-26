
#[cfg(test)]
mod zz_times {
    use super::*;
    use std::io::Write as _;
    use std::time::Instant;

    #[test]
    #[ignore = "measurement"]
    fn times() {
        let path = std::env::var_os("ZZ_FILE").map_or_else(|| std::env::temp_dir().join("zz-times.bin"), Into::into);
        if !path.exists() {
            let mut state = 1_u64;
            let mut file = File::create(&path).unwrap();
            let mut block = vec![0_u8; BLOCK];
            for _ in 0..1500 {
                for word in block.chunks_exact_mut(8) {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    word.copy_from_slice(&state.to_le_bytes());
                }
                file.write_all(&block).unwrap();
            }
            file.sync_all().unwrap();
        }
        let never = AtomicBool::new(false);
        let time = |name: &str| {
            assert!(MOST_WORKERS >= 24);
            let file = File::open(&path).unwrap();
            let start = Instant::now();
            match name {
                "whole" => drop(whole(&file, &never).unwrap()),
                "beside" => {
                    let of = Blocks { size: 0, digests: Vec::new() };
                    drop(of_blocks(&file, &of, &never).unwrap_err());
                }
                n => drop(blocks(&file, n.parse().unwrap(), &never, |_| ()).unwrap()),
            }
            println!("ZZ {name:>6} {:.2} s", start.elapsed().as_secs_f64());
        };
        println!("ZZ threads {:?}", thread::available_parallelism());
        match std::env::var("ZZ_ONE") {
            Ok(one) => time(&one),
            Err(_) => {
                for _ in 0..2 {
                    ["whole", "beside", "4", "8", "12", "16", "20", "24"].into_iter().for_each(&time);
                }
            }
        }
    }
}
