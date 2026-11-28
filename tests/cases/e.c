int main() {
    int *p = 0;
    prints("before\n");
    *p = 5;
    prints("not reached\n");
    return 0;
}
