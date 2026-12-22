# 🖼️ pastel-biota/iris

My self-hosted photo management infrastructure!

> [!NOTE]
> This repository does not have any frontend - the web interface is served by [📚 Iridescence](https://github.com/pastel-biota/iridescence).

## Features

- 💽 Is a headless HTTP REST API service without any frontend application.
- 📝 Easy to control / export - Filesystem + JSON file based state management (with managed SQLite index for faster querying)
- 🔐 Every request requires a session: each user sees only the photos whitelisted for them (see [Security notes](#security-notes))
- ↔️ Resizes into preconfigured various resolutions.
  - 📨 It's queued with resource gatekeeping! The resource won't suffer if many photos were uploaded at once
- 🔍 Parses the EXIF metadata and a HEX color close to the photo. Easy to provide rich experience with the photo
- 🧻 Post-processing of the parsed metadata. (Currently it just has removing the geolocation data though.)
- 🦀 It's rusty
  - A huge, HUGE shoutout to [various crates](/Cargo.toml) and Rust teams. 95% of my app's value is being delivered from these not even me

## How does this work? / Why though?

### Iris itself is just a service with HTTP REST API

Iris is intentionally being just a headless REST API service, not being coupled by any other interface.

This allows me to create various interface! I might be able to create some CLI frontend, or I can access/integrate with other system.

### Everything is based on the readable / easy-to-handle file format

This application records/serves the photo files in the local directory. 

- Uses full-on file system to store the resources, like:
  ```
  2026/
    03/
      202603-***-meta.json
      202603-***/
         202603-***-icon.webp
         202603-***-thumbnail.webp
         ...
  ```
- Photo's information is recorded as JSON!

This allows the state to be easily modifiable and trackable, and nothing is locked behind the weird binary arbitrary thingamajig.
Modify the JSON[^need-to-restart-iris] and the Iris' photo state is updated.

To improve the speed, the JSON payload is also saved to the SQLite by Iris as an index, and Iris will use that to provide faster (and much more sane) filtering and builk returning.
The JSON file is still canonical data, and SQLite index content is updated once the JSON file is modified[^need-to-restart-iris].

[^need-to-restart-iris]: Actually the Iris needs to be restarted to reflect the JSON file change. The file watcher will be added later

## Security notes

Iris is built for one person (or a few trusted people) managing their own photos. Read this before exposing it beyond your own machine.

### Who can see and do what

- **Without a session**, nothing is readable. The exception is `unrestricted_instance = true`, which turns off authentication altogether: **every photo, and its metadata, becomes readable by anyone who can reach Iris.**
- **A user** sees the photos whitelisted for them. With `has_full_image_access = true`, they see every photo.
- **Any logged-in user can write**: upload photos, and edit the metadata (tags, ...) of, or reprocess, the photos they can see. There is no read-only user yet, so only create accounts for people you trust with your library.
- **An administrator** (`administrator = true`) can also edit the whitelists and download the original / RAW files.

### Location data

GPS coordinates read from EXIF are kept in the metadata and returned to everyone who can see the photo. Only the positions listed in `[processors.hide_locations]` (e.g. your home) are stripped, and only from photos taken within ~3 km of them. The resized images themselves carry no EXIF.

If you share photos with others, list the places you do not want to reveal before uploading.

### Running Iris on a network

- Serve Iris over **HTTPS**, behind a reverse proxy that terminates TLS. Passwords and session tokens travel in every request.
- The rate limits key on the client's IP address, which is the TCP peer by default. Behind a reverse proxy every client shares the proxy's address, so either keep the limits on with that in mind or turn them off (`rate_limit = false`) on a private instance.
- Behind **Cloudflare** (e.g. a Cloudflare Tunnel) only, set `trust_cf_connecting_ip = true` to use the `CF-Connecting-IP` header. Do not set it when Iris can be reached directly: anyone could then pick their own IP address and slip past the rate limits.
- Only list the origins you use in `ingest.cors_origin`.

### Known limitations

- There is no logout endpoint: a session stays valid for 7 days, or until Iris restarts.
- There is no upper bound on the pixel size of an uploaded image (the upload itself is capped at 100 MB). A logged-in user can make Iris use a lot of memory.
- Generated images are served with `Cache-Control: public`. Do not put a shared cache (CDN, caching proxy) in front of Iris.
- Deleting a photo through the API is not implemented yet.
