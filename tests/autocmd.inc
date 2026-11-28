/* Boot 1 writes a 220 KB file; boot 2 (after a reset) must load it back from the FAT disk, then removes it. */
if (!fs_find("bigtest.txt")) {
    File *f = fs_create("bigtest.txt");
    for (int i = 0; i < 20000; i++) fs_put(f, "0123456789\n");
    dos_exec(disk_save(f) ? "echo BOOT1: wrote bigtest.txt" : "echo BOOT1: DISK WRITE FAILED");
    dos_exec("wc bigtest.txt");
} else {
    dos_exec("echo BOOT2: loaded from disk:");
    dos_exec("wc bigtest.txt");
    dos_exec("type bigtest.txt | sort | find /c 0123456789");
    dos_exec("del bigtest.txt");
    dos_exec("dir");
}
