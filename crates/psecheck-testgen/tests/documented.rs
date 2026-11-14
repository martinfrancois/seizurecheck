//! The list of real broadcasts and the rebuilds made from their findings.

use std::fmt::Write;

use psecheck_testgen::Samples;
use psecheck_testgen::broadcasts::{Broadcasts, Checked, Kind, Precision};
use psecheck_testgen::documented::{Basis, Covers, Expected, REBUILDS, Rebuild};
use psecheck_testgen::trace::Verdict;
use sha3::{Digest, Sha3_256};

fn listed() -> Broadcasts {
    Broadcasts::listed().expect("the list in docs/reference-set reads")
}

#[test]
fn the_list_reads_and_holds_every_documented_case() {
    let list = listed();
    let ids: Vec<&str> = list.all().iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids.len(), 26);
    let rebuildable = list
        .all()
        .iter()
        .filter(|entry| entry.precision == Precision::A)
        .count();
    assert_eq!(rebuildable, 10);
}

#[test]
fn the_list_names_each_rebuild_and_each_rebuild_names_its_entry() {
    let list = listed();
    let mut named: Vec<&str> = list
        .all()
        .iter()
        .flat_map(|entry| entry.rebuilds.iter().map(String::as_str))
        .collect();
    named.sort_unstable();
    let mut rebuilt: Vec<&str> = REBUILDS.iter().map(|rebuild| rebuild.name).collect();
    rebuilt.sort_unstable();
    assert_eq!(named, rebuilt);
    for rebuild in REBUILDS {
        let entry = rebuild
            .entry(&list)
            .unwrap_or_else(|| panic!("{} names a broadcast the list lacks", rebuild.name));
        assert!(
            entry.rebuilds.iter().any(|name| name == rebuild.name),
            "{} is not listed under {}",
            rebuild.name,
            entry.id
        );
    }
}

#[test]
fn every_case_with_a_rate_and_a_duration_has_a_rebuild() {
    for entry in listed().all() {
        if entry.precision == Precision::A {
            assert!(!entry.rebuilds.is_empty(), "{}", entry.id);
        }
    }
}

#[test]
fn only_a_documented_pass_is_rebuilt_without_a_rate() {
    let list = listed();
    let others: Vec<&str> = list
        .all()
        .iter()
        .filter(|entry| entry.precision != Precision::A && !entry.rebuilds.is_empty())
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(others, ["asa-2007-dolce-gabbana-watches"]);
}

#[test]
fn a_rebuild_of_a_whole_broadcast_expects_the_verdicts_of_the_list() {
    let list = listed();
    for rebuild in REBUILDS {
        let entry = rebuild.entry(&list).expect("listed");
        let verdict = match rebuild.expected {
            Expected::Fails(kind) => {
                assert_eq!(entry.kind, Some(kind), "{}", rebuild.name);
                Verdict::Fail
            }
            Expected::Passes => Verdict::Pass,
        };
        if rebuild.covers != Covers::Whole {
            continue;
        }
        assert_eq!(entry.pass, verdict == Verdict::Pass, "{}", rebuild.name);
        for rule_set in rebuild.rule_sets() {
            assert_eq!(
                entry.expected.get(rule_set),
                Some(&verdict),
                "{} under {rule_set:?}",
                rebuild.name
            );
        }
    }
}

#[test]
fn every_rebuild_rests_on_a_finding_read_in_full() {
    let list = listed();
    for rebuild in REBUILDS {
        let entry = rebuild.entry(&list).expect("listed");
        assert_eq!(entry.finding.checked, Checked::Finding, "{}", rebuild.name);
    }
}

#[test]
fn only_the_pokemon_rebuild_rests_on_a_secondary_source() {
    let reported: Vec<&str> = REBUILDS
        .iter()
        .filter(|rebuild| {
            rebuild
                .sequences
                .iter()
                .any(|sequence| matches!(sequence.duration_ms.basis, Basis::Reported(_)))
        })
        .map(|rebuild| rebuild.name)
        .collect();
    assert_eq!(reported, ["pokemon-episode-38"]);
}

#[test]
fn the_pokemon_rebuild_flashes_red_and_blue_at_12_hz_for_4_seconds() {
    let pokemon = &REBUILDS[0];
    assert_eq!(pokemon.name, "pokemon-episode-38");
    assert_eq!(pokemon.expected, Expected::Fails(Kind::Red));
    let sequence = &pokemon.sequences[0];
    // 4 s at 30000/1001 frames per second: frames 30 to 150, 120 frames, 4.004 s.
    assert_eq!(pokemon.frames_of(sequence), 30..150);
    assert_eq!(sequence.flashes.value, 48);
}

#[test]
fn a_sequence_flips_its_colour_as_evenly_as_whole_frames_allow() {
    let geo_news = REBUILDS
        .iter()
        .find(|rebuild| rebuild.name == "geo-news-2019")
        .expect("listed");
    let colours: Vec<bool> = geo_news
        .definition()
        .frames()
        .expect("renders")
        .skip(25)
        .take(26)
        .map(|frame| match frame.samples {
            Samples::Eight(samples) => samples[0] == 90,
            Samples::Sixteen(_) => panic!("8-bit video"),
        })
        .collect();
    // Six flashes in the 25 frames from frame 25: twelve changes, the last of them into the
    // second sequence at frame 50.
    let bright: Vec<usize> = colours
        .iter()
        .enumerate()
        .filter(|(_, bright)| **bright)
        .map(|(frame, _)| frame + 25)
        .collect();
    assert_eq!(bright, [28, 29, 32, 33, 36, 37, 40, 41, 44, 45, 48, 49]);
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to a String can't fail");
    }
    text
}

/// The SHA3-256 digest of a rebuild's frames: the samples of every frame in order.
fn digest(rebuild: &Rebuild) -> String {
    let mut hasher = Sha3_256::new();
    for frame in rebuild.definition().frames().expect("renders") {
        match frame.samples {
            Samples::Eight(samples) => hasher.update(&samples),
            Samples::Sixteen(_) => panic!("{}: 8-bit video", rebuild.name),
        }
    }
    hex(&hasher.finalize())
}

/// Pins the frames of every rebuild, so every platform tests the same frames.
#[test]
fn every_rebuild_renders_its_pinned_frames() {
    let digests: Vec<(&str, u64, String)> = REBUILDS
        .iter()
        .map(|rebuild| (rebuild.name, rebuild.frame_count(), digest(rebuild)))
        .collect();
    let pinned: Vec<(&str, u64, &str)> = vec![
        (
            "pokemon-episode-38",
            180,
            "e6d4489194c03c8db72b00973b50735263ba35cdb14515a12527badf6c064477",
        ),
        (
            "the-x-factor-2009",
            360,
            "a2bfff8cb1c4f700a9ca8e2e186f4567fbd4a50c1c83213f59b7622460eec103",
        ),
        (
            "bbc-news-at-ten-2010",
            375,
            "fe8df1345c829f2aea55303c0bd775829d1aa42854086d1e1f10518a268ac958",
        ),
        (
            "itv-news-2011",
            75,
            "e5588ecb3fe406ded60b5e6a27e5d36a728e9806aff913d40d5d4d068b2bc624",
        ),
        (
            "clubaholic-trailer-2014",
            775,
            "2f31fdf9e8f29e20bc9a4746c6f663628ee9ce00e2e7db7899cb58e6a9811937",
        ),
        (
            "south-east-today-2014",
            325,
            "a06ed84f8b6c59c37dafcfe0dca8276aef3045ca531136e2f3393d1dc873b139",
        ),
        (
            "the-voice-uk-2015",
            230,
            "e407971b618c6fa11e654c9cdd1c37842a83dd6b3a2230930a86d491a6ecec25",
        ),
        (
            "big-church-day-out-2015",
            180,
            "f7f5cc2d0eb36dc2a619e0734b258b113666b3e49d6a2086ddc877c2459ee3d3",
        ),
        (
            "geo-news-2019",
            825,
            "f51ddf6d9750a33594bf61954c0285c26b09e4f63f27d449e42b4e2033964fec",
        ),
        (
            "citroen-yes-small-words-2012",
            65,
            "8a4a4b2f89cb374c6b543e9eba0c542863ad22179cddc47a56a402276654b69e",
        ),
        (
            "citroen-yes-large-word-2012",
            100,
            "facdca9a2a2d247c42d2c90ae3bffa0df4ac3673fddec45f213c8e9c272fddaf",
        ),
        (
            "dolce-gabbana-watches-2007",
            200,
            "6cb9cfccbbdcd79b073afa7560dc4f122621e8ec8753dae4e13eeda70ddf4f57",
        ),
    ];
    assert_eq!(
        digests
            .iter()
            .map(|(name, frames, digest)| (*name, *frames, digest.as_str()))
            .collect::<Vec<_>>(),
        pinned
    );
}
