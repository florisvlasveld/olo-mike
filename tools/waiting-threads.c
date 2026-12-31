// What a program loses that starts more threads than it may use processors,
// when its threads wait for each other as llama.cpp's do (`ggml_barrier`):
// by asking again and again, without ever stepping aside. docs/MEASURED.md,
// "A model on this computer", has the figures.
//
//     gcc -O2 -pthread tools/waiting-threads.c -o waiting-threads
//     taskset -c 0-8 ./waiting-threads THREADS SECONDS [STEP_ASIDE_AFTER]
//
// The same work is shared out among the threads whatever their number, and
// they wait for each other after each share. It prints the rounds a second.

#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static int threads, step_aside_after;
static double seconds, begun;
static atomic_int arrived, passed, stop;
static long rounds;

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

static void wait_for_the_others(void) {
    int before = atomic_load(&passed), asked = 0;
    if (atomic_fetch_add(&arrived, 1) == threads - 1) {
        atomic_store(&arrived, 0);
        atomic_fetch_add(&passed, 1);
        return;
    }
    while (atomic_load(&passed) == before) {
#ifdef __aarch64__
        __asm__ volatile("yield"); // a hint to the processor; the thread stays on it
#elif defined(__x86_64__)
        __builtin_ia32_pause();
#endif
        if (step_aside_after && ++asked >= step_aside_after) {
            sched_yield();
            asked = 0;
        }
    }
}

static void *work(void *which) {
    volatile double x = 1;
    for (;;) {
        for (int i = 0; i < 20000 / threads; i++) x = x * 1.0000001 + 1e-9;
        wait_for_the_others();
        if (which == NULL) {
            rounds++;
            if (now() - begun > seconds) atomic_store(&stop, 1);
        }
        wait_for_the_others();
        if (atomic_load(&stop)) return NULL;
    }
}

int main(int count, char **words) {
    pthread_t all[64];
    if (count < 3 || (threads = atoi(words[1])) < 1 || threads > 64) {
        fprintf(stderr, "waiting-threads THREADS SECONDS [STEP_ASIDE_AFTER]\n");
        return 2;
    }
    seconds = atof(words[2]);
    step_aside_after = count > 3 ? atoi(words[3]) : 0;
    begun = now();
    for (long i = 0; i < threads; i++) pthread_create(&all[i], NULL, work, (void *)i);
    for (int i = 0; i < threads; i++) pthread_join(all[i], NULL);
    printf("%d threads: %.0f rounds a second\n", threads, rounds / (now() - begun));
}
