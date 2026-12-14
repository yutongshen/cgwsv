const context = new AudioContext({latencyHint: "playback"});
const buffers = new Map();
const effects = new Set();
let desiredMusic;
let activeMusic;
let loadingMusic;

function buffer(url) {
    if (!buffers.has(url)) {
        const decoded = fetch(url).then(response => {
            if (!response.ok) throw new Error("Audio HTTP " + response.status);
            return response.arrayBuffer();
        }).then(bytes => context.decodeAudioData(bytes)).catch(error => {
            buffers.delete(url);
            throw error;
        });
        buffers.set(url, decoded);
    }
    return buffers.get(url);
}

function source(samples, volume, loop) {
    const node = context.createBufferSource();
    const gain = context.createGain();
    gain.gain.value = volume;
    node.buffer = samples;
    node.loop = loop;
    node.connect(gain).connect(context.destination);
    node.onended = () => { node.disconnect(); gain.disconnect(); };
    return node;
}

function foreground() {
    return !document.hidden && document.hasFocus();
}

function syncFocus() {
    if (foreground()) {
        resumeAudio();
    } else {
        for (const node of effects) node.stop();
        if (context.state === "running") context.suspend().catch(console.warn);
    }
}
document.addEventListener("visibilitychange", syncFocus);
window.addEventListener("focus", syncFocus);
window.addEventListener("blur", syncFocus);

export function resumeAudio() {
    if (!foreground()) return;
    if (context.state !== "running") context.resume().catch(console.warn);
    if (desiredMusic) startMusic(desiredMusic);
}

async function startMusic(track) {
    if (loadingMusic === track || activeMusic?.track === track) return;
    loadingMusic = track;
    try {
        const samples = await buffer(track.url);
        if (desiredMusic !== track) return;
        const node = source(samples, track.volume, track.loop);
        node.loopStart = track.start;
        node.loopEnd = track.end;
        node.start();
        activeMusic?.node.stop();
        activeMusic = {track, node};
    } catch (error) {
        console.warn(error);
    } finally {
        if (loadingMusic === track) loadingMusic = undefined;
    }
}

export function setMusic(url, volume, loop, start, end) {
    if (desiredMusic?.url !== url) desiredMusic = {url, volume, loop, start, end};
    startMusic(desiredMusic);
}

export async function playEffect(url) {
    try {
        const samples = await buffer(url);
        if (!foreground()) return;
        // The original mixer provides 64 voices, including repeat presses of one cue.
        if (effects.size >= 64) {
            const oldest = effects.values().next().value;
            oldest.stop();
            effects.delete(oldest);
        }
        const node = source(samples, 1, false);
        effects.add(node);
        node.addEventListener("ended", () => effects.delete(node), {once: true});
        node.start();
    } catch (error) {
        console.warn(error);
    }
}
