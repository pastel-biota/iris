# Running Iris with Docker Compose

English | [日本語](README.ja.md)

An example setup that starts Iris together with its management console, [Iris Gardener](https://github.com/pastel-biota/iris-gardener).

```
examples/
  compose.yml
  config/
    iris.toml                  # The main configuration
    iris.secret.toml.example   # Template for the user definitions (password hashes)
  data/                        # Photo storage (/data inside the container)
    _def/tags.json             # Tag definitions
    _def/README.md             # About the JSON files in _def/
```

We recommend copying this directory outside the repository before using it, so that user hashes and photos do not pile up inside the repository.
`build: ..` in `compose.yml` is only used when you build Iris from this repository.

## First start

```sh
# 1. Prepare the user definition file
cp config/iris.secret.toml.example config/iris.secret.toml

# 2. Create a user (you will be asked for the password twice)
docker compose run --rm iris user --name admin --write-to-file /config/iris.secret.toml

# 3. Start
docker compose up -d
```

- Iris: http://localhost:8080 (API documentation at http://localhost:8080/docs)
- Iris Gardener: http://localhost:5174 (on the login screen, enter `http://localhost:8080` as the Iris URL)

### Make the user an administrator

The user created in step 2 is a regular user. To make it the owner's account, change the two values in the section appended to `config/iris.secret.toml` to `true`, then restart Iris.

```toml
[auth.entities.admin.user]
name = "admin"
password = "$2b$12$..."
has_full_image_access = true   # Can see every photo, regardless of the whitelist
administrator = true           # Can use the administrative API, such as editing whitelists
```

```sh
docker compose restart iris
```

### File ownership

The Iris container runs as UID / GID 1000 and writes to `config/` and `data/`. If your host user is not 1000, set it in `.env`.

```sh
echo "IRIS_UID=$(id -u)" >> .env
echo "IRIS_GID=$(id -g)" >> .env
```

## Configuration

`config/iris.toml` explains each setting. The ones you will most often change are:

- `host`: the domain of the session cookie. Set it to the host name you use to access Iris.
- `ingest.cors_origin`: the origins of clients that call the API from a browser. Add an origin when you open Iris Gardener at another URL, or when you run a public site (such as [Iridescence](https://github.com/pastel-biota/iridescence)).
- `image.sizes`: the resized images generated in the background. Iris Gardener uses `icon` and `thumbnail`.

Changes to the configuration file take effect when Iris restarts.

## Tags

The available tags are defined in `data/_def/tags.json`. Each tag belongs to a group, and is attached to a photo as `group:tag`.

```json
{
  "_v": "v1",
  "groups": {
    "<group name>": {
      "display": "<display name>",
      "tags": {
        "<tag name>": { "display": "<display name>" }
      }
    }
  }
}
```

Groups and tags can carry arbitrary values in `annotations`. They are meant for clients to control how things are displayed; Iris itself does not interpret them.

When you save the file, the change is picked up within a few seconds, without restarting Iris. See [`data/_def/README.md`](data/_def/README.md) for details.

## About the data

The contents of `data/` are the source of truth. If you edit a photo's `*-meta.json`, `_def/tags.json` or `_def/whitelist.json` directly, the change reaches Iris's index (`data/db.sqlite`) within a few seconds. You can delete `db.sqlite`; it is rebuilt from the files on the next start.

To back up, copying all of `config/` and `data/` is enough.

## Pinning the version

By default the latest release (`latest`) is used. To pin a version, write it in `.env`.

```sh
echo "IRIS_VERSION=v4.2.0" >> .env
```

To use a version that has not been released yet, you can build Iris from this repository.

```sh
docker compose build iris
```
