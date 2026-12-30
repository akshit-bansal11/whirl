//! Listings are written by hand, or of the shape yt-dlp gave for the local test server. None is
//! fetched from a site.

use std::path::PathBuf;

use super::*;

#[test]
fn only_one_whole_web_address_is_a_link() {
    let web = |url: &str| Some(Link::Web(url.to_owned()));
    let url = "https://example.com/watch?v=abc";
    assert_eq!(dropped_link(&[url]), web(url));
    assert_eq!(
        dropped_link(&[" \thttps://example.com/a \r\n"]),
        web("https://example.com/a")
    );
    // A browser's second form, address and title on two lines, is not one address.
    assert_eq!(
        dropped_link(&["https://example.com/a\nTitle", url]),
        web(url)
    );
    for text in [
        "see https://example.com",
        "https://a.com https://b.com",
        "file:///C:/x",
        "javascript:alert(1)",
        "example.com",
        "https://user@example.com",
        "",
    ] {
        assert_eq!(dropped_link(&[text]), None, "{text}");
    }
}

#[test]
fn addresses_of_this_pc_and_network_are_refused() {
    for host in [
        "localhost",
        "LOCALHOST.",
        "a.localhost",
        "printer.local",
        "router",
        "nas.home.arpa",
        "127.0.0.1",
        "127.1",
        "0x7f.0.0.1",
        "10.0.0.8",
        "172.16.3.4",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "2130706433",
        "[::1]",
        "[fe80::1]",
        "[fd00::2]",
        "[::ffff:192.168.0.1]",
        "127.0.0.%31",
        "１２７.0.0.1",
    ] {
        let url = format!("http://{host}:8080/x");
        assert_eq!(dropped_link(&[&url]), Some(Link::Local), "{host}");
    }
    for host in [
        "example.com",
        "example.com.",
        "8.8.8.8",
        "[2606:4700::1]",
        "xn--bcher-kva.de",
    ] {
        let url = format!("https://{host}/x");
        assert_eq!(
            dropped_link(&[&url]),
            Some(Link::Web(url.clone())),
            "{host}"
        );
    }
}

/// The shape of a large video site: pictures and sounds apart, several codecs.
const SITE: &str = r#"{"title":"A: \"big\" video?","duration":100,"formats":[
 {"format_id":"sb0","protocol":"mhtml","vcodec":"none","acodec":"none"},
 {"format_id":"139","protocol":"https","vcodec":"none","acodec":"mp4a.40.5","abr":48.8,"filesize":600000},
 {"format_id":"140","protocol":"https","vcodec":"none","acodec":"mp4a.40.2","abr":129.5,"filesize":1600000},
 {"format_id":"251","protocol":"https","vcodec":"none","acodec":"opus","abr":135.2,"filesize":1700000},
 {"format_id":"136","protocol":"https","vcodec":"avc1.64001f","acodec":"none","height":720,"fps":30,"tbr":1500,"filesize":20000000},
 {"format_id":"247","protocol":"https","vcodec":"vp9","acodec":"none","height":720,"fps":30,"tbr":1100,"filesize":15000000},
 {"format_id":"137","protocol":"https","vcodec":"avc1.640028","acodec":"none","height":1080,"fps":30,"tbr":4000,"filesize":50000000},
 {"format_id":"303","protocol":"https","vcodec":"vp09.00.41.08","acodec":"none","height":1080,"fps":60,"tbr":4500,"filesize":56000000},
 {"format_id":"313","protocol":"https","vcodec":"vp9","acodec":"none","height":2160,"fps":30,"tbr":18000},
 {"format_id":"18","protocol":"https","vcodec":"avc1.42001E","acodec":"mp4a.40.2","height":360,"fps":30,"tbr":500},
 {"format_id":"drm","protocol":"https","vcodec":"avc1","height":4320,"has_drm":true},
 {"format_id":"--exec","protocol":"https","vcodec":"avc1","height":99},
 {"format_id":"a b","protocol":"https","vcodec":"avc1","height":98},
 {"format_id":"r","protocol":"rtmp","vcodec":"avc1","height":97}],
 "subtitles":{"fr":[{"ext":"vtt","name":"French"}],"en":[{"ext":"vtt","name":"English"}],
   "de-DE":[{"ext":"vtt"}],"live_chat":[{"ext":"json"}],"bad lang":[]},
 "automatic_captions":{"es":[{"ext":"vtt"}]}}"#;

fn labels(choices: &[MenuChoice]) -> Vec<&str> {
    choices.iter().map(|c| c.label.as_str()).collect()
}

fn plan_of<'a>(plans: &'a [Plan], choice: &MenuChoice) -> &'a Plan {
    &plans[choice.id.parse::<usize>().expect("place")]
}

fn ids(plan: &Plan) -> (Option<&str>, Option<&str>) {
    (plan.video.as_deref(), plan.audio.as_deref())
}

#[test]
fn a_large_site_is_offered_by_container_height_rate_and_language() {
    let listing = parse_listing(SITE).expect("listing");
    let (menu, plans) = menu(&listing, "de");
    let items = &menu.pages[0].items;
    assert_eq!(
        items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        ["Best quality", "Video", "Audio", "Subtitles"]
    );
    // 2160 is only VP9: MP4 takes it, with AAC.
    assert_eq!(ids(&plans[0]), (Some("313"), Some("140")));
    assert_eq!(plans[0].output, Output::Video(Container::Mp4));

    let video = &items[1].options;
    assert_eq!(labels(video), ["MP4", "WEBM", "MKV"]);
    assert_eq!(
        labels(&video[0].options),
        ["2160p", "1080p", "720p", "360p"]
    );
    // H.264 before VP9 at the same height, and AAC with it.
    let full = &video[0].options[1];
    assert_eq!(ids(plan_of(&plans, full)), (Some("137"), Some("140")));
    assert_eq!(full.note.as_deref(), Some("52 MB H.264"));
    assert_eq!(labels(&video[1].options), ["2160p", "1080p", "720p"]);
    let webm = &video[1].options[1];
    assert_eq!(ids(plan_of(&plans, webm)), (Some("303"), Some("251")));
    assert_eq!(webm.note.as_deref(), Some("58 MB VP9 60fps"));
    assert_eq!(
        ids(plan_of(&plans, &video[2].options[3])),
        (Some("18"), None)
    );

    let audio = &items[2].options;
    assert_eq!(labels(audio), ["MP3", "M4A", "OPUS"]);
    // The best source is 135 kbps: the next step is 160.
    assert_eq!(
        labels(&audio[0].options),
        ["96 kbps", "128 kbps", "160 kbps"]
    );
    assert_eq!(
        labels(&audio[1].options),
        ["Original", "96 kbps", "128 kbps", "160 kbps"]
    );
    assert_eq!(
        ids(plan_of(&plans, &audio[1].options[0])),
        (None, Some("140"))
    );
    assert_eq!(
        ids(plan_of(&plans, &audio[2].options[0])),
        (None, Some("251"))
    );
    assert_eq!(
        plan_of(&plans, &audio[0].options[1]).output,
        Output::Sound(Sound::Mp3, Some(128))
    );

    assert_eq!(labels(&items[3].options), ["de-DE", "English", "French"]);
    assert_eq!(
        plan_of(&plans, &items[3].options[0]).output,
        Output::Subtitles {
            lang: "de-DE".to_owned(),
            auto: false
        }
    );
}

#[test]
fn best_is_mkv_when_mp4_would_lose_something() {
    let json = r#"{"formats":[
     {"format_id":"a","vcodec":"none","acodec":"vorbis"},
     {"format_id":"v","vcodec":"vp8","acodec":"none","height":720}]}"#;
    let listing = parse_listing(json).expect("listing");
    let (menu, plans) = menu(&listing, "en");
    assert_eq!(plans[0].output, Output::Video(Container::Mkv));
    let video = &menu.pages[0].items[1].options;
    assert_eq!(video[0].off.as_deref(), Some("No MP4 without re-encoding"));
    assert!(video[0].options.is_empty());
    assert_eq!(video[1].off, None);
}

/// As the local test server's streamed list was read: no codec for the sound.
#[test]
fn streamed_lists_and_plain_files_work_without_codecs() {
    let hls = r#"{"title":"master","formats":[
     {"format_id":"a-English","protocol":"m3u8_native","vcodec":"none","audio_ext":"mp4","video_ext":"none"},
     {"format_id":"600","protocol":"m3u8_native","vcodec":"avc1.64001f","acodec":"none","height":240,"tbr":600}],
     "subtitles":{}, "automatic_captions":{"en":[{"ext":"vtt"}]}}"#;
    let listing = parse_listing(hls).expect("listing");
    let (menu, plans) = menu(&listing, "en");
    assert_eq!(ids(&plans[0]), (Some("600"), Some("a-English")));
    let items = &menu.pages[0].items;
    assert_eq!(
        labels(&items[2].options[0].options),
        ["128 kbps", "192 kbps"]
    );
    assert_eq!(items[3].options[0].note.as_deref(), Some("auto"));

    let plain = r#"{"title":"direct","formats":[{"format_id":"mp4","protocol":"http","video_ext":"mp4","audio_ext":"none"}]}"#;
    let listing = parse_listing(plain).expect("listing");
    let (menu, plans) = super::menu(&listing, "en");
    assert_eq!(ids(&plans[0]), (Some("mp4"), None));
    assert_eq!(plans[0].output, Output::Auto);
    let labels: Vec<_> = menu.pages[0]
        .items
        .iter()
        .map(|i| i.label.as_str())
        .collect();
    assert_eq!(labels, ["Best quality", "Audio"]);
}

#[test]
fn hostile_and_useless_answers_are_refused_not_trusted() {
    let nested = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    for json in ["", "null", "[]", "7", "{}", "{\"formats\":{}}", &nested] {
        assert!(parse_listing(json).is_err(), "{:.20}", json);
    }
    let odd = r#"{"title":5,"formats":[null,{"format_id":7},{"format_id":"x","height":"tall","fps":-1}]}"#;
    let listing = parse_listing(odd).expect("one format is left");
    assert_eq!(listing.formats.len(), 1);
    assert_eq!(
        (listing.title.as_str(), listing.formats[0].height),
        ("", None)
    );
    assert_eq!(parse_listing(r#"{"is_live":true,"formats":[]}"#), Err(LIVE));
    assert_eq!(parse_listing(r#"{"live_status":"is_upcoming"}"#), Err(LIVE));
    let drm = r#"{"formats":[{"format_id":"1","has_drm":true}]}"#;
    assert_eq!(parse_listing(drm), Err(DRM));
}

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_command_line_is_fixed_and_ends_with_the_address() {
    let qjs = PathBuf::from("qjs.exe");
    let listing = parse_listing(SITE).expect("listing");
    let (_, plans) = menu(&listing, "en");
    let list = strings(&list_args(&qjs, "https://example.com/-x"));
    let fetch = strings(&fetch_args(&qjs, "https://example.com/-x", &plans[0], &qjs));
    for args in [&list, &fetch] {
        for wanted in [
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-exec",
            "--no-remote-components",
            "--no-playlist",
            "--windows-filenames",
            "--newline",
            "--no-js-runtimes",
            "quickjs:qjs.exe",
        ] {
            assert!(args.iter().any(|a| a == wanted), "{wanted}");
        }
        assert_eq!(args[args.len() - 2..], ["--", "https://example.com/-x"]);
        for never in [
            "--exec",
            "--netrc-cmd",
            "--cookies",
            "--enable-file-urls",
            "--write-link",
            "--downloader",
        ] {
            assert!(!args.iter().any(|a| a == never), "{never}");
        }
    }
    assert!(
        fetch
            .iter()
            .any(|a| a == "all[format_id='313'],all[format_id='140']")
    );
}

#[test]
fn progress_is_one_number_over_both_files() {
    let plan = Plan {
        video: Some("v".to_owned()),
        audio: Some("a".to_owned()),
        output: Output::Auto,
        sizes: [Some(230_000_000), Some(10_000_000)],
    };
    let mut progress = Progress::new(&plan);
    assert_eq!(progress.line("[download] 1%"), None);
    let (f, text) = progress
        .line("WP|v|downloading|12000000|230000000|NA|NA|NA")
        .expect("line");
    assert!((f - 12.0 / 240.0 * FETCHED).abs() < 1e-9, "{f}");
    assert_eq!(text, "12 of 240 MB");
    let (f, _) = progress
        .line("WP|v|finished|230000000|230000000|NA|NA|NA")
        .expect("line");
    let (g, _) = progress
        .line("WP|a|finished|10000000|10000000|NA|NA|NA")
        .expect("line");
    assert!(f < g && (g - FETCHED).abs() < 1e-9);

    // No sizes: the pieces count, and the bar never goes back.
    let plan = Plan {
        sizes: [None, None],
        audio: None,
        ..plan
    };
    let mut progress = Progress::new(&plan);
    let (f, _) = progress
        .line("WP|v|downloading|1024|NA|2000.0|3|6")
        .expect("line");
    assert!((f - 0.5 * FETCHED).abs() < 1e-9);
    let (g, _) = progress
        .line("WP|v|downloading|2048|NA|9000.0|1|6")
        .expect("line");
    assert_eq!(f, g);
}

#[test]
fn every_failure_has_plain_words() {
    for (said, start) in [
        (
            "ERROR: [x] This video is DRM protected",
            "This video is copy",
        ),
        (
            "ERROR: This live event will begin in 2 hours",
            "This is a live",
        ),
        (
            "ERROR: m3u8 download detected but ffmpeg could not be found",
            "This is a live",
        ),
        (
            "ERROR: Sign in to confirm you're not a bot",
            "The site refused",
        ),
        (
            "ERROR: HTTP Error 429: Too Many Requests",
            "The site refused",
        ),
        (
            "ERROR: HTTP Error 401: Unauthorized",
            "The site asks for a login",
        ),
        ("ERROR: Private video. Sign in", "The site asks for a login"),
        ("ERROR: HTTP Error 410: Gone", "The video is gone"),
        ("ERROR: Unsupported URL: https://x", "Whirl cannot download"),
        (
            "ERROR: [Errno 28] No space left on device",
            "The disk is full",
        ),
        (
            "ERROR: Failed to resolve 'x' ([Errno 11001] getaddrinfo failed)",
            "No connection",
        ),
        (
            "ERROR: [WinError 10061] actively refused (connection)",
            "No connection",
        ),
        (
            "ERROR: Unable to extract data; please report this issue",
            "The download tools may",
        ),
        (
            "WARNING: sign in\nERROR: something new",
            "The download failed",
        ),
    ] {
        let text = message(said);
        assert!(text.starts_with(start), "{said}: {text}");
        assert!(!text.contains(['\\', '/']), "{text}");
    }
}

#[test]
fn titles_become_safe_file_names() {
    assert_eq!(file_name("A: \"big\" video? / <2>|*"), "A big video 2");
    assert_eq!(file_name("..\\..\\evil.exe."), "evil.exe");
    assert_eq!(file_name("  ... "), "video");
    assert_eq!(file_name("nul"), "_nul");
    assert_eq!(file_name("COM1.txt"), "_COM1.txt");
    assert_eq!(file_name("a\u{202e}gpj.\nexe"), "agpj. exe");
    assert_eq!(file_name(&"é".repeat(500)).chars().count(), 120);
}

#[test]
fn addresses_that_programs_read_differently_are_refused() {
    for url in [
        "http://example.com\\@127.0.0.1/",
        "https://example.com/a#__youtubedl_smuggle=x",
        "https://example.com/\u{7}",
    ] {
        assert_eq!(dropped_link(&[url]), None, "{url}");
    }
    for url in [
        "http://①②⑦.⓪.⓪.①/",
        "http://example。com/",
        "http://١٢٧.0.0.1/",
    ] {
        assert_eq!(dropped_link(&[url]), Some(Link::Local), "{url}");
    }
    assert_eq!(
        dropped_link(&["HTTPS://Example.COM/A?b=C"]),
        Some(Link::Web("https://example.com/A?b=C".to_owned()))
    );
}
