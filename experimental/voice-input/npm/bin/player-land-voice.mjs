#!/usr/bin/env node
import { createWriteStream, existsSync, mkdirSync, readFileSync, renameSync, rmSync, unlinkSync } from 'node:fs';
import { get as httpsGet } from 'node:https';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const REPO = 'zhangyuzhangyu233/Player-Land';
const DEFAULT_TAG = 'v0.1.5-rc1';
const ASSET_NAME = 'player-land-voice-windows-x64.exe';
const BINARY_NAME = 'player-land-voice.exe';
const LEGACY_BINARY_NAME = 'ktp-exp-voice.exe';

const __dirname = dirname(fileURLToPath(import.meta.url));
const pkg = JSON.parse(readFileSync(resolve(__dirname, '..', 'package.json'), 'utf8'));

function moduleDir() {
  const base = process.env.LOCALAPPDATA || process.env.APPDATA || tmpdir();
  return join(base, 'KTP-Island', 'experimental', 'voice-input');
}

function moduleExePath() {
  return join(moduleDir(), BINARY_NAME);
}

function printHelp() {
  console.log(`Player Land Voice Module CLI (${pkg.version})

Usage:
  npx player-land-voice                  Install or update player-land-voice.exe into Player Land
  npx player-land-voice --update         Force re-download the latest module binary
  npx player-land-voice --uninstall      Remove the installed voice module from Player Land
  npx player-land-voice --tag <vX.Y.Z>   Download from a specific GitHub Release tag (default: ${DEFAULT_TAG})
  npx player-land-voice --test           Run an offline engine connectivity check via the module
  npx player-land-voice -- <args...>     Forward arbitrary CLI arguments directly to player-land-voice.exe
  npx player-land-voice --version        Show package version
  npx player-land-voice --help           Show this help message
`);
}

function downloadFile(url, dest, redirects = 0) {
  if (redirects > 8) {
    return Promise.reject(new Error('Too many redirects while downloading voice module.'));
  }
  return new Promise((resolveDone, rejectDone) => {
    const req = httpsGet(
      url,
      {
        headers: {
          'User-Agent': `player-land-voice-npm/${pkg.version}`,
          Accept: 'application/octet-stream',
        },
      },
      (res) => {
        if (
          res.statusCode &&
          res.statusCode >= 300 &&
          res.statusCode < 400 &&
          res.headers.location
        ) {
          res.resume();
          downloadFile(res.headers.location, dest, redirects + 1).then(resolveDone, rejectDone);
          return;
        }
        if (res.statusCode !== 200) {
          res.resume();
          rejectDone(new Error(`Download failed (HTTP ${res.statusCode}): ${url}`));
          return;
        }
        const total = Number(res.headers['content-length'] || 0);
        let received = 0;
        let lastPct = -1;
        const out = createWriteStream(dest);
        res.on('data', (chunk) => {
          received += chunk.length;
          if (total > 0) {
            const pct = Math.min(100, Math.floor((received / total) * 100));
            if (pct !== lastPct && (pct % 10 === 0 || pct === 100)) {
              lastPct = pct;
              process.stdout.write(`\rDownloading ${ASSET_NAME}... ${pct}%`);
            }
          }
        });
        res.pipe(out);
        out.on('finish', () => {
          out.close(() => {
            if (total > 0) process.stdout.write('\n');
            resolveDone();
          });
        });
        out.on('error', (err) => {
          try { unlinkSync(dest); } catch {}
          rejectDone(err);
        });
      },
    );
    req.on('error', rejectDone);
  });
}

async function ensureInstalled(tag, forceUpdate) {
  const dir = moduleDir();
  const exe = moduleExePath();
  mkdirSync(dir, { recursive: true });

  if (forceUpdate || !existsSync(exe)) {
    const tmpPath = `${exe}.part`;
    const url = `https://github.com/${REPO}/releases/download/${tag}/${ASSET_NAME}`;
    console.log(`Fetching ${ASSET_NAME} (${tag})...`);
    await downloadFile(url, tmpPath);
    try {
      if (existsSync(exe)) unlinkSync(exe);
    } catch {}
    renameSync(tmpPath, exe);

    // Clean up legacy ktp-exp-voice.exe if present.
    const legacy = join(dir, LEGACY_BINARY_NAME);
    if (existsSync(legacy)) {
      try { unlinkSync(legacy); } catch {}
    }
  }
  return exe;
}

async function main() {
  const argv = process.argv.slice(2);
  let tag = DEFAULT_TAG;
  let forceUpdate = false;
  let uninstall = false;
  let runOfflineTest = false;
  const passthrough = [];

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--') {
      passthrough.push(...argv.slice(i + 1));
      break;
    }
    if (a === '--help' || a === '-h') {
      printHelp();
      return;
    }
    if (a === '--version' || a === '-v') {
      console.log(`player-land-voice ${pkg.version}`);
      return;
    }
    if (a === '--update' || a === '--force') {
      forceUpdate = true;
      continue;
    }
    if (a === '--uninstall') {
      uninstall = true;
      continue;
    }
    if (a === '--test') {
      runOfflineTest = true;
      continue;
    }
    if (a === '--tag' && i + 1 < argv.length) {
      tag = argv[++i];
      continue;
    }
    passthrough.push(a);
  }

  if (uninstall) {
    const dir = moduleDir();
    if (existsSync(dir)) {
      rmSync(dir, { recursive: true, force: true });
      console.log(`Removed voice module directory: ${dir}`);
    } else {
      console.log('Voice module is not installed.');
    }
    return;
  }

  if (process.platform !== 'win32' || process.arch !== 'x64') {
    console.error('player-land-voice currently provides Windows x64 binaries only.');
    process.exit(1);
  }

  const exe = await ensureInstalled(tag, forceUpdate);

  if (runOfflineTest) {
    const res = spawnSync(exe, ['--endpoint', 'windows-offline', '--test'], {
      stdio: 'inherit',
    });
    process.exit(res.status ?? 0);
  }

  if (passthrough.length > 0) {
    const res = spawnSync(exe, passthrough, { stdio: 'inherit' });
    process.exit(res.status ?? 0);
  }

  const ver = spawnSync(exe, ['--version'], { encoding: 'utf8' });
  const reported = (ver.stdout || '').trim() || `player-land-voice ${pkg.version}`;
  console.log(`Installed ${reported}`);
  console.log(`Path: ${exe}`);
  console.log('Player Land -> Settings -> Experimental will detect it automatically.');
}

main().catch((err) => {
  console.error(`Error: ${err.message}`);
  process.exit(1);
});
