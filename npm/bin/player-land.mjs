#!/usr/bin/env node
import { createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, unlinkSync } from 'node:fs';
import { get as httpsGet } from 'node:https';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const REPO = 'zhangyuzhangyu233/Player-Land';
const __dirname = dirname(fileURLToPath(import.meta.url));
const pkg = JSON.parse(readFileSync(resolve(__dirname, '..', 'package.json'), 'utf8'));

function defaultTagForVersion(ver) {
  // Cargo/npm SemVer `0.1.5-rc.1` maps cleanly to GitHub tag `v0.1.5-rc1`.
  const normalized = ver.replace(/-rc\.(\d+)$/, '-rc$1');
  return `v${normalized}`;
}

function defaultAssetVersion(tag) {
  return tag.replace(/^v/i, '');
}

function cacheRoot() {
  const base = process.env.LOCALAPPDATA || process.env.APPDATA || tmpdir();
  return join(base, 'PlayerLand', 'npm-cache');
}

function printHelp() {
  console.log(`Player Land CLI (${pkg.version})

Usage:
  npx player-land [file-or-url]     Download (once), cache, and launch Player Land
  npx player-land --install         Download and launch the Windows Setup.exe wizard
  npx player-land --update          Force re-download the latest patch for the release tag
  npx player-land --tag <vX.Y.Z>    Use a specific GitHub Release tag (default: ${defaultTagForVersion(pkg.version)})
  npx player-land --clean-cache     Remove cached portable binaries
  npx player-land --version         Show CLI version
  npx player-land --help            Show this help message
`);
}

function downloadFile(url, dest, redirects = 0) {
  if (redirects > 8) {
    return Promise.reject(new Error('Too many redirects while downloading release asset.'));
  }
  return new Promise((resolveDone, rejectDone) => {
    const req = httpsGet(
      url,
      {
        headers: {
          'User-Agent': `player-land-npm/${pkg.version}`,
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
            if (pct !== lastPct && (pct % 5 === 0 || pct === 100)) {
              lastPct = pct;
              process.stdout.write(`\rDownloading Player Land... ${pct}%`);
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

function findExe(dir) {
  const candidates = [
    join(dir, 'PlayerLand', 'PlayerLand.exe'),
    join(dir, 'PlayerLand.exe'),
    join(dir, 'KTP-Island', 'KTP-Island.exe'),
    join(dir, 'KTP-Island.exe'),
  ];
  return candidates.find((p) => existsSync(p)) || null;
}

async function main() {
  const argv = process.argv.slice(2);
  let tag = defaultTagForVersion(pkg.version);
  let runInstaller = false;
  let forceUpdate = false;
  let cleanCache = false;
  const passthrough = [];

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--help' || a === '-h') {
      printHelp();
      return;
    }
    if (a === '--version' || a === '-v') {
      console.log(`player-land ${pkg.version}`);
      return;
    }
    if (a === '--install') {
      runInstaller = true;
      continue;
    }
    if (a === '--update' || a === '--patch' || a === '--force') {
      forceUpdate = true;
      continue;
    }
    if (a === '--clean-cache') {
      cleanCache = true;
      continue;
    }
    if (a === '--tag' && i + 1 < argv.length) {
      tag = argv[++i];
      continue;
    }
    passthrough.push(a);
  }

  if (cleanCache) {
    const root = cacheRoot();
    if (existsSync(root)) {
      rmSync(root, { recursive: true, force: true });
      console.log(`Cleared cache: ${root}`);
    } else {
      console.log('Cache is already empty.');
    }
    return;
  }

  if (process.platform !== 'win32' || process.arch !== 'x64') {
    console.error('Player Land currently provides Windows x64 binaries only.');
    process.exit(1);
  }

  const ver = defaultAssetVersion(tag);
  const targetDir = join(cacheRoot(), tag);
  mkdirSync(targetDir, { recursive: true });

  if (runInstaller) {
    const setupName = `PlayerLand-${ver}-Windows-x64-Setup.exe`;
    const setupPath = join(targetDir, setupName);
    if (forceUpdate || !existsSync(setupPath)) {
      const url = `https://github.com/${REPO}/releases/download/${tag}/${setupName}`;
      console.log(`Fetching installer ${tag}...`);
      await downloadFile(url, setupPath);
    }
    console.log(`Launching ${setupName}...`);
    const child = spawn(setupPath, [], { detached: true, stdio: 'ignore' });
    child.unref();
    return;
  }

  let exe = forceUpdate ? null : findExe(targetDir);
  if (!exe) {
    if (forceUpdate && existsSync(targetDir)) {
      rmSync(targetDir, { recursive: true, force: true });
      mkdirSync(targetDir, { recursive: true });
    }
    const zipName = `PlayerLand-${ver}-Windows-x64-Portable.zip`;
    const zipPath = join(targetDir, zipName);
    const url = `https://github.com/${REPO}/releases/download/${tag}/${zipName}`;
    console.log(`Fetching Player Land ${tag} (Windows x64)...`);
    await downloadFile(url, zipPath);
    console.log('Extracting portable package...');
    execFileSync(
      'powershell.exe',
      [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        `Expand-Archive -LiteralPath '${zipPath.replace(/'/g, "''")}' -DestinationPath '${targetDir.replace(/'/g, "''")}' -Force`,
      ],
      { stdio: 'inherit' },
    );
    try { unlinkSync(zipPath); } catch {}
    exe = findExe(targetDir);
    if (!exe) {
      throw new Error(`Could not locate PlayerLand.exe inside extracted ${zipName}`);
    }
  }

  const child = spawn(exe, passthrough, {
    cwd: dirname(exe),
    detached: true,
    stdio: 'ignore',
  });
  child.unref();
}

main().catch((err) => {
  console.error(`Error: ${err.message}`);
  process.exit(1);
});
