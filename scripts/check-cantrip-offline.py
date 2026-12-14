"""macOS opt-in smoke test. Uses synthetic audio and already installed weights only."""
import argparse
import json
import os
from pathlib import Path
import re
import select
import shutil
import socket
import subprocess
import tempfile
import time
import wave


def speak(folder, phrase):
    source = folder / 'sentence.aiff'
    output = folder / 'sentence.wav'
    subprocess.run(['/usr/bin/say', '-o', source, phrase], check=True)
    subprocess.run(['/usr/bin/afconvert', source, output, '-f', 'WAVE', '-d', 'LEI16@16000', '-c', '1'], check=True)
    with wave.open(str(output), 'rb') as reader:
        assert reader.getframerate() == 16000 and reader.getsampwidth() == 2
        return reader.readframes(reader.getnframes())


def private_helpers():
    """Read process identity only. Never inspect command arguments or environments."""
    rows = subprocess.check_output(['/bin/ps', '-axo', 'pid=,ppid=,pgid=,comm='], text=True)
    for row in rows.splitlines():
        fields = row.split(None, 3)
        if len(fields) == 4 and Path(fields[3]).name in ('ollama', 'llama-server'):
            yield tuple(map(int, fields[:3]))


def check_editor(binary, root, config, env):
    """Uses installed generative weights. Never connect to a pre-existing service."""
    config.write_text(config.read_text().replace('enabled=false', 'enabled=true'))
    audio = root / 'archive' / 'editing' / 'audio.wav'
    audio.parent.mkdir(parents=True)
    speech = speak(root, 'Please keep all twelve copies. Do not delete the original document. '
                         'I will review the final draft tomorrow morning.')
    with wave.open(str(audio), 'wb') as wav:
        wav.setparams((1, 2, 16000, 0, 'NONE', ''))
        wav.writeframes(speech)
    (audio.parent / 'captured').touch()
    with socket.socket() as existing:
        existing.bind(('127.0.0.1', 0))
        existing.listen()
        env = dict(env, OLLAMA_HOST=f'127.0.0.1:{existing.getsockname()[1]}')

        def run(*args, stdin=None, replay=False):
            groups = set()
            deadline = time.monotonic() + 240
            with subprocess.Popen([binary, 'cloud', *args], env=env, text=True, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
                while True:
                    try:
                        out, err = process.communicate(stdin, timeout=0.2)
                        break
                    except subprocess.TimeoutExpired:
                        stdin = None
                        if time.monotonic() > deadline:
                            process.kill()
                            raise
                        if not groups:
                            groups.update(pid for pid, parent, group in private_helpers()
                                          if parent == process.pid and group == pid)
                result = subprocess.CompletedProcess(process.args, process.returncode, out, err)
            result.check_returncode()
            assert not select.select([existing], [], [], 0)[0], 'Contacted inherited Ollama host'
            if replay:
                assert not groups, 'A saved edit should not start a new editor'
            elif 'edited on device with Ollama' in result.stderr:
                assert groups, 'Did not observe the private Ollama child'
            if groups:
                for _ in range(30):
                    if not any(pid in groups or group in groups for pid, _, group in private_helpers()):
                        break
                    time.sleep(0.1)
                else:
                    raise AssertionError('Private inference worker still running after shutdown')
            return result

        ready = run('prepare-offline', '--language', 'en')
        assert 'Local speech: ready' in ready.stdout and 'Local editing: ready' in ready.stdout
        output = run('transcribe', str(audio), '--resume', '--provider', 'openrouter', '--postproc')
        take = audio.parent
        recognition, = take.glob('speech-*.json')
        cleanup, = take.glob('cleanup-*.json')
        original = json.loads(recognition.read_text())[2]
        assert original['provider'] == 'local'
        edited = json.loads(cleanup.read_text())[2]
        assert edited['model'].startswith('On device') and edited['basic_windows'] == 0
        assert edited['text'].strip() and edited['text'] == output.stdout.strip()
        run_dir, = take.glob('resume-*')
        raw, final = run_dir / 'raw.txt', run_dir / 'final.txt'
        assert raw.read_text() == original['text'] and final.read_text() == edited['text']
        assert all(f.stat().st_mode & 0o077 == 0 for f in (recognition, cleanup, raw, final))
        # A second recovery must read the complete edit without generating it again.
        saved = cleanup.stat().st_mtime_ns
        replay = run('transcribe', str(audio), '--resume', '--provider', 'openrouter', '--postproc', replay=True)
        assert replay.stdout == output.stdout and cleanup.stat().st_mtime_ns == saved
        print('Recovered both versions and reused the edit from', edited['model'], flush=True)
        for mode in ('clean', 'elevate'):
            raw = 'i never i would never order twelve copies of the same document'
            result = run('postproc', '--mode', mode, stdin=raw)
            assert re.search(r'edited on device with (Ollama|Apple Intelligence)', result.stderr), result.stderr
            assert result.stdout.strip() and result.stdout.strip() != raw
            print(f'{mode} edited a false start, inherited server untouched', flush=True)


def check_structural(binary, root, source, config, env):
    """Stress the small English editor on a Mac without Apple Intelligence."""
    config.write_text(config.read_text().replace('enabled=false', 'enabled=true'))
    shutil.copytree(source / 'cleanup-v3', root / 'models' / 'cleanup-v3')
    env = dict(env, OLLAMA_MODELS=str(root / 'empty-ollama'))
    original = ' '.join(f'Um please keep copy {i} and do not delete the original document.'
                        for i in range(1, 721)) + ' The closing word is pineapple.'
    result = subprocess.run([binary, 'cloud', 'postproc', '--mode', 'clean'], input=original,
                            capture_output=True, text=True, env=env, timeout=240, check=True)
    out = result.stdout.strip()
    assert re.findall('[0-9]+', out) == [str(n) for n in range(1, 721)]
    assert len(re.findall(r'\bnot\b', out.lower())) == 720
    assert 'pineapple' in out[-60:].lower()
    local = result.stderr.count('edited on device with Cleanup v3')
    total = result.stderr.count('Part ')
    assert local and total > 1, 'Expected multiple sections and a working English Cleanup v3 model'
    print(f'Cleanup v3 edited {local}/{total} parts. All 720 counts, negatives and ending intact.', flush=True)
    config.write_text(config.read_text().replace('enabled=true', 'enabled=false'))


def check(binary, minutes, root, editor, structural):
    models = root / 'models'
    models.mkdir()
    source = Path.home() / 'Library/Application Support/cantrip/models'
    for f in source.glob('*.gguf*'):
        if f.name.endswith(('.gguf', '.verified.json')):
            (models / f.name).symlink_to(f)
    config = root / 'config.toml'
    config.write_text('[transcription]\nprovider="gemini"\nfallback_local=false\nlanguage="en-US"\n'
                      '[vocabulary]\nterms=[]\nreplacements=[]\n[post_processing]\nenabled=false\n')
    env = dict(os.environ, CANTRIP_OFFLINE='1', CANTRIP_CONFIG=str(config), CANTRIP_APPLICATION_SUPPORT_DIR=str(root))
    for key in ['GEMINI_API_KEY', 'OPENROUTER_API_KEY']:
        env.pop(key, None)
    if editor:
        check_editor(binary, root, config, env)
        config.write_text(config.read_text().replace('enabled=true', 'enabled=false'))
    if structural:
        check_structural(binary, root, source, config, env)
    folder = root / 'archive' / 'test'
    folder.mkdir(parents=True)
    audio = folder / 'audio.wav'
    sentences = [speak(root, phrase) for phrase in (
        'Keep the original recording and do not delete the backup.',
        'After lunch I will write a summary of our design meeting.',
        'Use the same microphone for each of the three speakers.',
        'We have enough time to review all of the suggestions.',
        'The next step is to check the printed copy for errors.',
    )]
    marker = speak(root, 'End of the recording. The final word is pineapple.')
    with wave.open(str(audio), 'wb') as wav:
        wav.setparams((1, 2, 16000, 0, 'NONE', ''))
        n = 0
        while wav.tell() < minutes * 60 * 16000:
            wav.writeframesraw(sentences[n % len(sentences)] + bytes(8000))
            n += 1
        wav.writeframesraw(marker)
        duration = wav.tell() / 16000
    (folder / 'captured').touch()
    cmd = [binary, 'cloud', 'transcribe', str(audio), '--provider', 'gemini', '--resume']
    print(f'Checking {duration:.1f} seconds of synthetic speech with the cloud disabled', flush=True)
    first = subprocess.check_output(cmd, env=env, text=True, timeout=1800)
    chunks = sorted(folder.glob('speech-*.json'))
    assert len(chunks) >= max(1, minutes // 4)
    stored = [json.loads(f.read_text())[2] for f in chunks]
    assert all(item['provider'] == 'local' and item['text'].strip() for item in stored)
    assert 'pineapple' in first[-160:].lower(), first[-160:]
    assert first.strip() == ' '.join(item['text'] for item in stored)
    # Replaying with no model at the profile path exercises the durable checkpoints.
    models.rename(root / 'hidden')
    second = subprocess.check_output(cmd, env=env, text=True, timeout=60)
    assert second == first
    print(f'{len(chunks)} local sections, {len(first.split())} recognized words, last marker present, replay identical')
    # A clean offline start with no weights must be distinguishable from readiness.
    missing = subprocess.run([binary, 'cloud', 'prepare-offline'], env=env, text=True,
                             capture_output=True, timeout=30)
    assert missing.returncode != 0 and 'Local speech: unavailable' in missing.stdout
    assert not list(models.glob('*.gguf*'))
    print('Missing weights reported without a download')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('binary', type=Path)
    parser.add_argument('--editor', action='store_true', help='also require a working local generative editor')
    parser.add_argument('--structural', action='store_true',
                        help='test English Cleanup v3 on a Mac without Apple Intelligence')
    parser.add_argument('--minutes', type=int, default=45, choices=range(1, 121), metavar='1..120')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='cantrip-offline-') as temp:
        check(args.binary.resolve(strict=True), args.minutes, Path(temp), args.editor, args.structural)
