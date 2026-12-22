# Iris + Iridescence with Docker Compose

Run [Iris](https://github.com/pastel-biota/iris) (the photo API) and [Iridescence](https://github.com/pastel-biota/iridescence) (its web UI) on your machine, log in, and upload your first photo.

| Service     | Version | URL                     |
| ----------- | ------- | ----------------------- |
| Iris        | v4.2.0  | http://localhost:8080   |
| Iridescence | v4.1.1  | http://localhost:3000   |

Both images are **built from source** at the pinned Git tags, so the URLs and ports can be embedded into Iridescence at build time. The first build takes a while, mostly compiling Iris.

## Requirements

- Docker with Compose v2 (BuildKit, which is the default, is needed to build from Git URLs)
- Ports 8080 and 3000 free on `127.0.0.1` (to change them, see [Changing the ports](#changing-the-ports))

## 1. Get this directory

Only this directory is needed. For example:

```sh
git clone https://github.com/pastel-biota/iris.git
cd iris/examples/compose
```

## 2. Build

```sh
docker compose build
```

## 3. Create your user

Iris reads its users from `config/auth.toml`. Create it from the example, then let the Iris CLI append your user. It asks for the password interactively and writes only its bcrypt hash.

```sh
cp config/auth.toml.example config/auth.toml

docker compose run --rm iris-cli \
  user -c /app/config/server.toml -c /app/config/auth.toml \
  --name alice --write-to-file /app/config/auth.toml
```

- Replace `alice` with the user name you want. Choose your own password: there is no default account.
- `iris-cli` is a one-off service defined in `compose.yaml`. It runs as root so that it can append to `config/auth.toml` (the file stays yours), and it uses a throwaway storage directory instead of the real one.
- Some `ERROR r2d2: database is locked` lines may be printed at startup; they are harmless.

Open `config/auth.toml` and set both flags of your user to `true`, so that you can see private photos and use the administrative endpoints:

```toml
[auth.entities.alice.user]
name = "alice"
password = "$2b$12$..."           # written by the CLI
has_full_image_access = true
administrator = true
```

`config/auth.toml` contains password hashes: keep it private (it is listed in `.gitignore`).

## 4. Start

```sh
docker compose up -d
docker compose logs -f iris   # wait for "Iris will be serving at http://0.0.0.0:8080", then Ctrl-C
```

## 5. Log in and upload a photo

1. Open http://localhost:3000 and log in with the user from step 3.
2. Press **追加** (Add) and choose a photo. Iris accepts photos with **EXIF metadata**, as written by cameras and phones; images without it, such as screenshots, are rejected.
3. Open the **ぜんぶ** (All) tab: the photo appears there. Resized versions are generated in the background, so the image can take a moment to show up.

Sessions are kept in memory: after Iris restarts, log in again.

### Uploading with curl instead

Requires `curl` and `jq`.

```sh
# Read the password without echoing it (works in bash and zsh)
printf 'Password: '; stty -echo; read -r IRIS_PASSWORD; stty echo; echo

# Log in and keep the session key. jq builds the JSON, so quotes or backslashes in the password are escaped.
TOKEN=$(jq -n --arg username alice --arg password "$IRIS_PASSWORD" '{$username, $password}' \
  | curl -s -X POST http://localhost:8080/auth/login -H 'content-type: application/json' -d @- \
  | jq -r .response.session_key)
unset IRIS_PASSWORD

# Upload (the form field must be named "file")
curl -X POST http://localhost:8080/photos \
  -H "authorization: Bearer $TOKEN" \
  -F "file=@/path/to/photo.jpg"
```

A `201` response contains the registered photo. Uploading the same file again returns `409`.

The full API reference is served by Iris at http://localhost:8080/docs.

## Who can see your photos

Without logging in, nothing: the photo list, the metadata and the images all answer `401 Unauthorized`. Only the login endpoint and the API documentation (`/docs`, `/openapi.json`) are reachable.

- Users with `has_full_image_access = true` see every photo, **including GPS positions** in the metadata (see [Privacy settings](#privacy-settings)). Other users only see the photos shared with them through whitelists.
- `unrestricted_instance = true` under `[auth]` would let anyone who is not logged in see every photo. Do not set it on an instance others can reach.

## Where the data lives

| What                            | Where                                              |
| ------------------------------- | -------------------------------------------------- |
| Server settings                 | `config/server.toml`                               |
| Users (password hashes)         | `config/auth.toml`                                 |
| Photos, metadata (JSON), index  | the `iris-storage` Docker volume (`/app/iris-storage`) |

Iris keeps every photo's metadata as a readable JSON file next to the image files; the SQLite database in the same volume is only an index rebuilt from them.

To back up, copy the volume, for example:

```sh
docker run --rm -v iris-example_iris-storage:/data -v "$PWD":/backup debian:bookworm-slim \
  tar czf /backup/iris-storage.tar.gz -C /data .
```

## Changing the ports

The same URL (`http://localhost:<port>`) is used by your browser and by Iridescence's server, which shares Iris' network. So when you change a port, change it everywhere:

1. Create `.env`:
   ```sh
   IRIS_PORT=18080
   IRIDESCENCE_PORT=13000
   ```
2. In `config/server.toml`, update `listen` (`0.0.0.0:18080`) and `cors_origin` (`["http://localhost:13000"]`).
3. Rebuild Iridescence, because the URLs are embedded at build time, and restart:
   ```sh
   docker compose build iridescence
   docker compose up -d
   ```

## Privacy settings

By default, nothing is hidden: GPS positions from your photos are stored and shown. Use `[processors.hide_locations]` in `config/server.toml` to strip positions near places such as your home, and `[processors.hide_params]` to hide shooting parameters for specific cameras.

## Stopping and removing

To stop, keeping the photos:

```sh
docker compose down
```

> [!WARNING]
> The next command **deletes the `iris-storage` volume: all photos and metadata are lost.** Back it up first (see [Where the data lives](#where-the-data-lives)) if you want to keep them.

```sh
docker compose down -v
```

## Notes

- This setup listens on `127.0.0.1` only and uses plain HTTP. To expose it on a network, put it behind a reverse proxy with HTTPS, update `host`, `cors_origin`, the Iridescence build URLs and `COOKIE_DOMAIN` to your domain, and set `rate_limit = true` in `config/server.toml`.
- Behind a reverse proxy, Iris takes the client IP from the `CF-Connecting-IP` header if present, otherwise from the connection (the proxy). Unless you use Cloudflare, make the proxy drop `CF-Connecting-IP` sent by clients, or the rate limit can be avoided.
