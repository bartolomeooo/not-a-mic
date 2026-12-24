#include <CoreAudio/AudioServerPlugIn.h>
#include <dlfcn.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define FRAMES 512
#define CHECK(condition)                                                   \
    do {                                                                   \
        if (!(condition)) {                                                \
            fprintf(stderr, "line %d failed: %s\n", __LINE__, #condition); \
            exit(1);                                                       \
        }                                                                  \
    } while (0)

static AudioServerPlugInDriverRef driver;

static OSStatus changed(AudioServerPlugInHostRef host, AudioObjectID object, UInt32 count,
                        const AudioObjectPropertyAddress *addresses) {
    return 0;
}
static OSStatus copy(AudioServerPlugInHostRef host, CFStringRef key, CFPropertyListRef *data) {
    *data = NULL;
    return 0;
}
static OSStatus write_setting(AudioServerPlugInHostRef host, CFStringRef key, CFPropertyListRef data) {
    return 0;
}
static OSStatus delete_setting(AudioServerPlugInHostRef host, CFStringRef key) {
    return 0;
}
static OSStatus request(AudioServerPlugInHostRef host, AudioObjectID device, UInt64 action, void *info) {
    return 0;
}
static const AudioServerPlugInHostInterface host = {changed, copy, write_setting, delete_setting, request};

static UInt32 get(AudioObjectID object, UInt32 selector, UInt32 scope, UInt32 size, void *data) {
    AudioObjectPropertyAddress address = {selector, scope, kAudioObjectPropertyElementMain};
    CHECK((*driver)->GetPropertyData(driver, object, 0, &address, 0, NULL, size, &size, data) == 0);
    return size;
}

static UInt32 streams(AudioObjectID device, UInt32 scope, AudioObjectID *stream) {
    return get(device, kAudioDevicePropertyStreams, scope, sizeof *stream, stream) / sizeof *stream;
}

static void check_name(AudioObjectID device, UInt32 selector, CFStringRef expected) {
    CFStringRef name;
    get(device, selector, kAudioObjectPropertyScopeGlobal, sizeof name, &name);
    CHECK(CFEqual(name, expected));
}

int main(int argc, char **argv) {
    CHECK(argc == 2);
    void *library = dlopen(argv[1], RTLD_NOW);
    CHECK(library);
    void *(*create)(CFAllocatorRef, CFUUIDRef) = dlsym(library, "BlackHole_Create");
    CHECK(create);
    driver = create(NULL, kAudioServerPlugInTypeUUID);
    CHECK(driver);
    CHECK((*driver)->Initialize(driver, &host) == 0);

    AudioObjectID devices[2], input, output, none;
    get(kAudioObjectPlugInObject, kAudioPlugInPropertyDeviceList, kAudioObjectPropertyScopeGlobal,
        sizeof devices, devices);
    AudioObjectID mic = devices[0], playback = devices[1];

    check_name(mic, kAudioObjectPropertyName, CFSTR("Not a Mic"));
    check_name(playback, kAudioDevicePropertyDeviceUID, CFSTR("NotAMic_2_UID"));

    UInt32 hidden;
    get(mic, kAudioDevicePropertyIsHidden, kAudioObjectPropertyScopeGlobal, sizeof hidden, &hidden);
    CHECK(!hidden);
    get(playback, kAudioDevicePropertyIsHidden, kAudioObjectPropertyScopeGlobal, sizeof hidden, &hidden);
    CHECK(hidden);

    CHECK(streams(mic, kAudioObjectPropertyScopeInput, &input) == 1);
    CHECK(streams(mic, kAudioObjectPropertyScopeOutput, &none) == 0);
    CHECK(streams(playback, kAudioObjectPropertyScopeOutput, &output) == 1);
    CHECK(streams(playback, kAudioObjectPropertyScopeInput, &none) == 0);

    CHECK((*driver)->StartIO(driver, playback, 1) == 0);
    CHECK((*driver)->StartIO(driver, mic, 2) == 0);
    double phase = 0, heard_phase = 0;
    for (int block = 0; block < 400; block++) {
        float buffer[FRAMES * 2];
        for (int i = 0; i < FRAMES; i++, phase += 0.05)
            buffer[2 * i] = buffer[2 * i + 1] = sin(phase);
        AudioServerPlugInIOCycleInfo cycle = {0};
        cycle.mCurrentTime.mSampleTime = (block + 1) * FRAMES;
        cycle.mOutputTime.mSampleTime = (block + 2) * FRAMES;
        CHECK((*driver)->DoIOOperation(driver, playback, output, 1, kAudioServerPlugInIOOperationWriteMix,
                                       FRAMES, &cycle, buffer, NULL) == 0);
        if (block < 2) continue;
        cycle.mInputTime.mSampleTime = block * FRAMES;
        CHECK((*driver)->DoIOOperation(driver, mic, input, 2, kAudioServerPlugInIOOperationReadInput,
                                       FRAMES, &cycle, buffer, NULL) == 0);
        for (int i = 0; i < FRAMES; i++, heard_phase += 0.05)
            CHECK(fabs(buffer[2 * i] - sin(heard_phase)) < 1e-4);
    }
    CHECK((*driver)->StopIO(driver, mic, 2) == 0);
    CHECK((*driver)->StopIO(driver, playback, 1) == 0);
    puts("driver ok");
    return 0;
}
