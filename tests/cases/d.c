struct Node { int val; struct Node *next; };
struct Node pool[3];

int main() {
    for (int i = 0; i < 3; i++) { pool[i].val = i * 100; if (i < 2) pool[i].next = &pool[i + 1]; }
    struct Node *n = pool; int total = 0;
    while (n) { printf("node %3d\n", n->val); total += n->val; n = n->next; }
    printf("total = %d\n", total);
    return 0;
}
/* A global array placed first lives at the lowest address: its pointer must still be non-NULL. */
