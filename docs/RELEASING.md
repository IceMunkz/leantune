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
