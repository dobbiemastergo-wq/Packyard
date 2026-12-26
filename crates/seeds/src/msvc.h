// Cubiomes is written for GCC and Clang. This is what Microsoft's compiler lacks.
static __inline int __builtin_popcountll(unsigned long long x)
{
    int count = 0;
    for (; x; x &= x - 1)
        count++;
    return count;
}
