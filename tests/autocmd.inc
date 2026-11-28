/* Boot 1 creates a directory + file; boot 2 (after a reset) must find them on the FAT disk. */
if (!fs_find("proj")) {
    dos_exec("md proj");
    dos_exec("md proj/deep");
    dos_exec("echo written in boot one > proj/deep/a.txt");
    dos_exec("echo BOOT1: created proj/deep/a.txt");
} else {
    dos_exec("echo BOOT2: loaded from disk:");
    dos_exec("tree");
    dos_exec("type proj/deep/a.txt");
    dos_exec("cd proj");
    dos_exec("dir");
}
