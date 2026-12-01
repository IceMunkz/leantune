# Releasing Leantune

Releases are built and tested by GitHub, not on anyone's PC. You make the
version bump and a tag; GitHub does the rest and leaves a draft for you to
check.

## Steps

1. **Bump the version** in `Cargo.toml` (`[workspace.package]`) and
   `package.json`, then run this so `Cargo.lock` follows:

   ```powershell
   cargo update --workspace --offline
   ```

   Save these files as UTF-8 *without* a BOM. PowerShell 5.1's
   `Set-Content -Encoding utf8` adds one, and that breaks the build.

2. **Write the changes** at the top of `CHANGELOG.md`, under a heading like
   `## 0.6.0 (2026-12-15)`. This text goes straight into the release notes,
   so write it for the people who use Leantune: what's new and what it means
   for them, in plain words.

3. **Merge it to `main`** through a pull request, with CI passing.

4. **Tag it** on `main` and push the tag:

   ```powershell
   git tag v0.6.0
   ```

   ```powershell
   git push origin v0.6.0
   ```

5. **Let GitHub build it.** The
   [Release workflow](../.github/workflows/release.yml) checks that the tag
   matches the version in `Cargo.toml` and `package.json` and that the
   CHANGELOG has a section for it, runs every test, builds the installer,
   checks it still asks for administrator rights, and writes the release
   notes: what's new, plain install steps, the safety promises and the
   installer's SHA-256. It also records proof that GitHub built it, which
   anyone can check with `gh attestation verify`. Then it creates a **draft**
   release called "Leantune 0.6.0".

6. **Check the draft** on the [Releases](https://github.com/IceMunkz/leantune/releases)
   page, then click **Publish release**.

## After publishing: antivirus false positives

The installer isn't code signed yet, so some antivirus engines flag it with
generic "machine learning" or "heuristic" labels. Each new version has a new
file hash, so each one needs its own reports. Most vendors clear it within a
few days.

1. **Check it on VirusTotal by its hash.** The release notes give the
   SHA-256; open `https://www.virustotal.com/gui/file/<sha256>`. Only if it
   has no result yet, upload the installer there.

2. **Make the kit** with the engines that flag it, and their detection names
   if you have them:

   ```powershell
   .\scripts\false-positive-kit.ps1 -Version 0.6.0 -Vendors 'Sophos=Generic ML PUA (PUA)','Ikarus','G DATA'
   ```

   It reads the installer's name, size and hash from the release and writes
   `false-positives/0.6.0.md`: for each vendor, the subject, the message, the
   address or web form, and a link that opens the email in your mail app.
   It never sends or uploads anything. The folder is gitignored, so you can
   keep your own notes in the kit. Vendor addresses (from
   [VirusTotal's list](https://docs.virustotal.com/docs/false-positive-contacts))
   are at the top of the script; edit them there.

3. **Send the emails and fill in the web forms** with the kit's text,
   attaching the installer to the forms. G DATA's form has a captcha you need
   to tick yourself. Fill in any `[detection name]` the kit left open.

4. **Re-check after a few days.** Click **Reanalyze** on VirusTotal and see
   the count drop. Send a reminder to any vendor that still flags it.

Code signing (applied for with SignPath, pending) is the lasting fix: signed
installers build a reputation that carries over from one version to the next.

## Practice run

On GitHub, open **Actions → Release → Run workflow**. It runs every step
except the attestation and the release itself, then keeps the installer and
the notes it would have used as a download on the run's page. Nothing is
tagged or published.

## If it fails

The run's log says what went wrong, for example a tag that doesn't match the
version. Fix it on `main`, then move the tag and push it again:

```powershell
git push --delete origin v0.6.0
```

```powershell
git tag -f v0.6.0
```

```powershell
git push origin v0.6.0
```

## The website

The features page at https://icemunkz.github.io/leantune/ is `docs/index.html`,
with the technical details in `docs/technical.html` and their shared style and
script in `docs/assets/`. GitHub Pages serves them from the `main` branch's
`docs/` folder (`docs/.nojekyll` keeps it a plain static site, no build step). It links to the latest release, so it needs no
change for a new version. If a release adds a feature or changes a promise,
update the page the same way as the README: check the wording against the code.
