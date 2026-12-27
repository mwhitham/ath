# Running ath-host from its container image

Each release publishes the `ath-host` container image to the GitHub Container
Registry as `ghcr.io/mwhitham/ath-host:3.3.0` and `ghcr.io/mwhitham/ath-host:latest`,
for `linux/amd64` and `linux/arm64`. The release also holds `ath-host-image.json`,
which gives the digest of the image and of each platform's image. A digest is a
code that names one exact image.

This folder holds an example for one virtual machine, and the steps for a Railway
template. Neither holds any secret.

## Docker Compose on a virtual machine

- `docker-compose.yml` runs the released image with a named volume for the records,
  a health check, and a clean stop. It also runs Caddy, a web server that gets an
  HTTPS certificate and passes requests to the host.
- `ath-host.json` holds the host's settings. It names no secret: a secret, such as
  a libSQL token, goes in an environment variable that the settings name.
- `Caddyfile` tells Caddy the host's address.

[Run ath-host with Docker](https://ath.fit/docs/developers/host/run-with-docker)
gives every step. In short:

1. Copy the three files to a folder on the machine. The machine's address must point
   to it, with ports 80 and 443 open.
2. Write the address in `public_url` and `sign_in.audience` in `ath-host.json`, and
   on the first line of `Caddyfile` that is not a comment. Write the sign-in
   provider's issuer in `sign_in.issuer`, and who runs the host in
   `operator_disclosure`.
3. Make the backups folder for the host's user, user ID 10001:
   `sudo install -d -o 10001 -g 10001 -m 700 backups`.
4. Start: `docker compose up -d`. `docker compose ps` shows the host as `healthy`
   once it answers `/v1/capabilities`.
5. Create the first owner:
   `docker compose exec ath-host ath-host setup --config /config/ath-host.json --issuer <issuer> --subject <subject>`.

`docker compose stop` sends the host SIGTERM. The host then takes no new connections,
finishes the requests it has, and exits. The Compose file gives it 30 seconds.

`host/tests/deploy.rs` checks these files. The settings must be a valid
configuration, and the Compose file must run the image of the current version. The
docs page must show each file as it is. When the version changes, change the image
tag here, in `docker-compose.yml`, and on the docs page.

## A Railway template, for one person's own record

Railway can run the image from a template, a saved project that someone else
deploys with one click. The template suits one person who hosts their own record.
It does not suit a service that holds other people's records.

The reason is Railway's data processing agreement. Its Exhibit A lists "Sensitive
Data or Special Categories of Data: None". Health data, such as heart rate, sleep,
and injury reports, is a special category of personal data under the GDPR. A
service that stores other people's health data needs a provider whose agreement
covers it.

### What the repository holds for it

Nothing beyond the released image. A Railway template is made in Railway's
dashboard, and it stores its own copy of each setting. Railway's older settings
files, `railway.json` and `railway.toml`, are deprecated, and Railway stops reading
them on 1 January 2027. Their replacement, `.railway/railway.ts`, describes a project
for the Railway command line to apply. Railway's documentation does not say that a
template reads it, so the repository has none.

### Steps for the maintainer to publish the template

These steps come from Railway's documentation. They have not been run on Railway.

1. After the release, open the `ath-host` package on GitHub, under the repository's
   packages, and make it public. A package's first push to the GitHub Container
   Registry is private, and Railway cannot pull a private image without a
   credential.
2. In Railway, create an empty project. Add a service, choose **Docker Image**, and
   enter `ghcr.io/mwhitham/ath-host:3.3.0`. Name the service `ath-host`.
3. Right-click the service, choose **Attach Volume**, and set the mount path to
   `/data`. The host keeps the records there.
4. On the service's **Variables** tab, add these variables:
   - `SIGN_IN_ISSUER`: the sign-in provider's issuer, the exact address it writes
     into its tokens. Use a test provider for step 6. The template keeps no value
     here, so the person who deploys writes their own.
   - `ATH_HOST_SETTINGS`: the host's settings, below. Railway replaces each
     `${{...}}` with the variable it names. `RAILWAY_PUBLIC_DOMAIN` is the service's
     public address, such as `ath-host-production.up.railway.app`.

     ```json
     {"listen": "0.0.0.0:8080", "public_url": "https://${{RAILWAY_PUBLIC_DOMAIN}}", "data_directory": "/data", "storage": {"kind": "directory"}, "sign_in": {"issuer": "${{SIGN_IN_ISSUER}}", "audience": "https://${{RAILWAY_PUBLIC_DOMAIN}}"}, "operator_disclosure": "This host is run by the athlete whose record it holds, on Railway. The record is stored on a Railway volume."}
     ```

     With WorkOS, the person who deploys also adds
     `"jwks_uri": "https://<AuthKit domain>/oauth2/jwks"` to `sign_in`, as
     [Sign in with WorkOS](https://ath.fit/docs/developers/host/sign-in-with-workos)
     shows.
   - `PORT`: `8080`. Railway's health check calls the port in this variable. The
     host listens on the port in `listen`, so the two must match.
   - `RAILWAY_RUN_UID`: `0`. Railway mounts a volume for the root user, and the
     image's own user, user ID 10001, cannot write to it. This variable runs the
     container as root, which Railway's volume documentation gives as the fix.
   - `RAILWAY_DEPLOYMENT_DRAINING_SECONDS`: `30`. This is the time between SIGTERM
     and SIGKILL when Railway stops or replaces the host. Railway's default is 0
     seconds, which gives the host no time to finish open requests.
5. On the **Settings** tab, set the healthcheck path to `/v1/capabilities`. Under
   **Public Networking**, generate a domain on port 8080. Keep one replica: a service
   with a volume cannot have more, and one host owns a data folder.
6. Deploy. Then test it from scratch, as Railway's publishing terms ask:
   - Open `https://<domain>/v1/capabilities`. Check that `operator_disclosure` is
     the text above.
   - Run `railway ssh` for the service, then
     `ath-host setup --issuer <issuer> --subject <subject>`. With no `--config`, it
     reads `ATH_HOST_SETTINGS`.
   - Sign in from an app with that account, and read the record.
   - Redeploy, and check that the log of the old deployment ends with
     `ath-host stopped`.
7. On the project's **Settings**, choose **Generate Template from Project**. In the
   template composer, check each setting above, and that `SIGN_IN_ISSUER` has no
   value. Then create the template, and publish it from the workspace's Templates
   page.
8. Deploy the published template into a new project, and repeat step 6.
9. Add the template's **Deploy on Railway** button to a docs page for Railway, with
   the template's address. Railway's publishing page gives the button's Markdown.

On each release, change the image tag in the template to the new version. A release
with a new SQL step also needs `ath-host migrate`. See
[Upgrade a host](https://ath.fit/docs/developers/host/upgrade-a-host).

### Check these on Railway

Railway's documentation does not settle these points, so check each one in step 6:

- That `ATH_HOST_SETTINGS` is set in a `railway ssh` session. If it is not, `setup`
  prints its usage and stops.
- That `RAILWAY_PUBLIC_DOMAIN` has a value in a project deployed from the template.
  Railway users have reported it empty in some template deployments.
- That the template composer asks the person who deploys for `SIGN_IN_ISSUER`.
