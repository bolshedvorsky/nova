//! The host implementation of `Fs` (what the commander's tests run on) behaves like the FAT volume.
use nova_fs::std_fs::StdFs;
use nova_fs::{read_file, write_file, Fs, FsError, OpenMode};

fn setup(tag: &str) -> (std::path::PathBuf, StdFs) {
    let d = std::env::temp_dir().join(format!("novafs-{}-{}", std::process::id(), tag));
    std::fs::create_dir_all(&d).unwrap();
    let f = StdFs::new(&d, "/");
    (d, f)
}

#[test]
fn files_directories_and_case_insensitive_names() {
    let (d, mut f) = setup("a");
    f.create_dir("/Docs").unwrap();
    assert_eq!(f.create_dir("/docs"), Err(FsError::Exists), "same name in another case");
    write_file(&mut f, "/docs/Readme.TXT", b"hello").unwrap();
    assert_eq!(read_file(&mut f, "/DOCS/readme.txt", 100).unwrap(), b"hello");
    assert_eq!(f.stat("/docs/README.txt").unwrap().size, 5);
    assert!(f.stat("/docs").unwrap().is_dir);
    let l = f.list("/docs", 10).unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].name, "Readme.TXT", "the name keeps its case");
    assert_eq!(f.list("/docs", 0).unwrap().len(), 0);
    assert_eq!(f.stat("/nope"), Err(FsError::NotFound));
    assert_eq!(f.remove_dir("/docs"), Err(FsError::NotEmpty));
    assert_eq!(f.remove_file("/docs"), Err(FsError::IsDir));
    f.remove_file("/docs/readme.txt").unwrap();
    f.remove_dir("/docs").unwrap();
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn open_modes_and_never_overwriting() {
    let (d, mut f) = setup("b");
    let fd = f.open("/x", OpenMode::CreateNew).unwrap();
    f.write(fd, b"abcdef").unwrap();
    f.set_len(fd, 3).unwrap();
    f.close(fd).unwrap();
    assert_eq!(f.open("/X", OpenMode::CreateNew), Err(FsError::Exists));
    assert_eq!(read_file(&mut f, "/x", 100).unwrap(), b"abc");
    let fd = f.open("/x", OpenMode::Create).unwrap();
    f.close(fd).unwrap();
    assert_eq!(f.stat("/x").unwrap().size, 3, "Create keeps the content");
    let fd = f.open("/x", OpenMode::Truncate).unwrap();
    f.close(fd).unwrap();
    assert_eq!(f.stat("/x").unwrap().size, 0);
    assert_eq!(f.open("/missing", OpenMode::Read), Err(FsError::NotFound));
    f.create_dir("/dir").unwrap();
    assert_eq!(f.open("/dir", OpenMode::Read), Err(FsError::IsDir));
    assert_eq!(f.read(99, &mut [0u8; 4]), Err(FsError::Invalid));
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn rename_never_overwrites_and_directories_can_be_refused() {
    let (d, mut f) = setup("c");
    write_file(&mut f, "/a", b"1").unwrap();
    write_file(&mut f, "/b", b"2").unwrap();
    assert_eq!(f.rename("/a", "/B"), Err(FsError::Exists));
    assert_eq!(f.rename("/a", "/A"), Err(FsError::Exists), "case-only rename needs a temporary name, as on FAT");
    f.rename("/a", "/c").unwrap();
    f.create_dir("/dir").unwrap();
    f.no_dir_rename = true;
    assert_eq!(f.rename("/dir", "/dir2"), Err(FsError::Unsupported));
    f.no_dir_rename = false;
    f.rename("/dir", "/dir2").unwrap();
    assert_eq!(f.rename("/ghost", "/z"), Err(FsError::NotFound));
    f.rescan();
    assert_eq!(f.rescans, 1);
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn relative_paths_use_the_current_directory() {
    let (d, mut f) = setup("d");
    f.create_dir("/work").unwrap();
    let mut g = StdFs::new(&d, "/work");
    write_file(&mut g, "note.txt", b"n").unwrap();
    write_file(&mut g, "../top.txt", b"t").unwrap();
    assert_eq!(read_file(&mut f, "/work/note.txt", 10).unwrap(), b"n");
    assert_eq!(read_file(&mut f, "/top.txt", 10).unwrap(), b"t");
    assert_eq!(g.cwd(), "/work");
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn argument_splitting_honours_quotes() {
    use nova_fs::args::{parse_args, quote_arg};
    assert_eq!(parse_args("prog a  b"), ["prog", "a", "b"]);
    assert_eq!(parse_args("prog \"two words\" x\"y z\"w \"\" last"), ["prog", "two words", "xy zw", "", "last"]);
    assert_eq!(parse_args("  "), Vec::<String>::new());
    assert_eq!(parse_args("\"unterminated quote"), ["unterminated quote"]);
    assert_eq!(quote_arg("a b"), "\"a b\"");
    assert_eq!(parse_args(&format!("p {} {}", quote_arg("a b"), quote_arg(""))), ["p", "a b", ""]);
}

#[test]
fn write_file_replaces_an_existing_file_only_when_the_new_content_is_written() {
    use nova_fs::{read_file, std_fs::StdFs, write_file, Fs, FsError};
    let root = std::env::temp_dir().join(format!("nova-fs-replace-{}", std::process::id()));
    std::fs::create_dir_all(root.join("d")).unwrap();
    let mut fs = StdFs::new(&root, "/d");
    write_file(&mut fs, "Note.txt", b"old").unwrap();
    fs.full = true;
    assert_eq!(write_file(&mut fs, "note.txt", b"new and longer"), Err(FsError::NoSpace));
    assert_eq!(read_file(&mut fs, "/d/Note.txt", 99).unwrap(), b"old");
    fs.full = false;
    write_file(&mut fs, "/d/NOTE.TXT", b"new").unwrap();
    let names: Vec<String> = fs.list("/d", 9).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Note.txt"]);                                  // the stored letter case, and nothing left beside it
    assert_eq!(read_file(&mut fs, "note.txt", 99).unwrap(), b"new");
    // a new file that cannot be written is not left behind, empty
    fs.full = true;
    assert_eq!(write_file(&mut fs, "other.txt", b"x"), Err(FsError::NoSpace));
    assert!(fs.stat("other.txt").is_err());
    std::fs::remove_dir_all(&root).unwrap();
}
