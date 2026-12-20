# Iris + Iridescence on Kubernetes (k3s)

Plain manifests (applied with `kubectl apply -k`) for running [Iris](https://github.com/pastel-biota/iris) and [Iridescence](https://github.com/pastel-biota/iridescence) on your own cluster.

They are written for and checked against **[k3s](https://k3s.io/)** defaults:

- the `local-path` storage class (k3s' default) for the photo volume
- the Traefik Ingress controller bundled with k3s for `ingress.yaml`

Other clusters work too if you set a storage class and an Ingress class (see the comments in `iris.yaml` and `ingress.yaml`).

| File                | What                                                                  |
| ------------------- | --------------------------------------------------------------------- |
| `iris.yaml`         | Iris: PersistentVolumeClaim, Deployment (1 replica, `Recreate`), Service |
| `iridescence.yaml`  | Iridescence: Deployment, Service                                       |
| `server.toml`       | Iris configuration, turned into the `iris-config` ConfigMap            |
| `auth.toml.example` | Template for the users file, which goes into the `iris-auth` Secret    |
| `ingress.yaml`      | Optional Ingress example (not applied by default)                      |
| `kustomization.yaml`| Ties everything together in the `iris` namespace                       |

## Before you start

- **Images.** Iris uses `ghcr.io/pastel-biota/iris:v4.2.0`. Iridescence embeds its URLs at build time, so **you build and push your own Iridescence image** (step 2).
- **Hostnames.** Iridescence's server side calls Iris through the same public URL as the browser, so both need real hostnames that resolve from your browser **and** from inside the cluster. The examples use:
  - `https://photos.example.com` for Iridescence
  - `https://api.photos.example.com` for Iris

  Keep both under one parent domain (`photos.example.com` here): the login cookie is issued for it so that the browser sends it to Iris too.

  The Iris hostname must also resolve **from inside the cluster** (Pods use the cluster DNS, which forwards to the node's resolver), because Iridescence's server side calls it for login and page rendering.
- **Storage.** Iris stores photos, their JSON metadata and a SQLite index on one volume. It runs as a single replica with the `Recreate` strategy so that two Pods never open the data at the same time. Size the PVC in `iris.yaml` for your library (the example asks for 20Gi).

  With k3s' `local-path`, the data lives on the node under `/var/lib/rancher/k3s/storage/`, and the Pod stays on that node. local-path volumes are host directories, so `fsGroup` is not applied to them; the provisioner creates them world-writable, which lets the non-root Iris user (uid 10001) write. With other storage classes, `fsGroup: 10001` in `iris.yaml` takes care of it.

## 1. Configure Iris

Edit `server.toml`:

- `host`: the parent domain (`photos.example.com`)
- `cors_origin`: Iridescence's URL (`https://photos.example.com`)
- `[processors.hide_locations]`: places (such as your home) whose GPS positions should be removed from uploaded photos

## 2. Build your Iridescence image

```sh
docker build \
  --build-arg VITE_IRIS_BASE_URL=https://api.photos.example.com \
  --build-arg VITE_IRIDESCENCE_BASE_URL=https://photos.example.com \
  -t registry.example.com/you/iridescence:v4.1.1 \
  https://github.com/pastel-biota/iridescence.git#v4.1.1
docker push registry.example.com/you/iridescence:v4.1.1
```

Then set the image in `kustomization.yaml` (`images:`) and the cookie domain in `iridescence.yaml` (`COOKIE_DOMAIN`). If the registry is private, add `imagePullSecrets` to the Deployment.

**Without a registry (k3s):** build on any machine, then import the image directly into k3s' containerd on the node that will run it:

```sh
docker save registry.example.com/you/iridescence:v4.1.1 | sudo k3s ctr images import -
```

The tag is not `latest`, so Kubernetes uses the imported image instead of pulling (`imagePullPolicy: IfNotPresent`). On a multi-node cluster, import it on every node that may run Iridescence, or use a registry.

## 3. Create your user

Users are stored as bcrypt hashes in `auth.toml`. Let the Iris CLI write yours. It asks for the password interactively; choose your own, as there is no default account.

```sh
cp auth.toml.example auth.toml

docker run --rm -it --user root --tmpfs /app/iris-storage -v "$PWD":/work \
  ghcr.io/pastel-biota/iris:v4.2.0 \
  /app/iris user -c /work/server.toml -c /work/auth.toml \
  --name alice --write-to-file /work/auth.toml
```

- `--user root` lets the CLI append to the file you own on the host.
- The CLI also opens the storage directory (and its SQLite index) at startup, and stops if the directory does not exist. `--tmpfs` gives it a throwaway one.
- Run it in a throwaway container like this, **not** inside the Iris Pod: running it as root against the real volume leaves a root-owned database that the server can no longer write.
- Some `ERROR r2d2: database is locked` lines may be printed at startup; they are harmless.

Open `auth.toml` and set `has_full_image_access` and `administrator` to `true` for your account. Then store it as a Secret:

```sh
kubectl create namespace iris
kubectl -n iris create secret generic iris-auth --from-file=auth.toml=./auth.toml
```

`auth.toml` is listed in `.gitignore`. Delete your local copy or keep it somewhere safe.

## 4. Deploy

The manifests use fixed names (`iris`, `iridescence`, `iris-storage`, ...). Applying them to a namespace that already has resources with those names **overwrites** them, so first make sure the namespace has none:

```sh
kubectl -n iris get deploy,svc,pvc   # expect "No resources found"
```

To use another namespace, change `namespace:` in `kustomization.yaml` and `-n iris` in the commands of this guide.

```sh
kubectl apply -k .
kubectl -n iris rollout status deployment/iris
```

## 5. Check Iris with port-forward

Before setting up the Ingress, you can talk to the API directly:

```sh
kubectl -n iris port-forward service/iris 8080:80
```

In another terminal:

```sh
curl -s http://localhost:8080/openapi.json | head -c 200; echo

# Read the password without echoing it (works in bash and zsh)
printf 'Password: '; stty -echo; read -r IRIS_PASSWORD; stty echo; echo

# Build the JSON with jq, so that quotes or backslashes in the password are escaped
TOKEN=$(jq -n --arg username alice --arg password "$IRIS_PASSWORD" '{$username, $password}' \
  | curl -s -X POST http://localhost:8080/auth/login -H 'content-type: application/json' -d @- \
  | jq -r .response.session_key)
unset IRIS_PASSWORD

# Upload a photo (must contain EXIF metadata, as written by cameras and phones)
curl -X POST http://localhost:8080/photos -H "authorization: Bearer $TOKEN" -F "file=@/path/to/photo.jpg"
```

The API reference is at http://localhost:8080/docs.

Iridescence cannot be tried this way: its URLs point to the public hostnames.

## Before exposing Iris

**What people who are not logged in can see.** With this configuration, nothing: the photo list, the metadata and the images all answer `401 Unauthorized` without a session. Only the login endpoint and the API documentation (`/docs`, `/openapi.json`) are reachable.

- Logged-in users with `has_full_image_access = true` see every photo, **including GPS positions** in the metadata unless removed by `[processors.hide_locations]`. Users without it only see the photos shared with them through whitelists.
- Do **not** set `unrestricted_instance = true` under `[auth]` on an exposed instance: it lets anyone who is not logged in see every photo, as if they had full access.

**Rate limiting.** `server.toml` keeps Iris' rate limit on (`rate_limit = true`): at most 5 login attempts per minute and 100 requests per second per client IP.

- Iris takes the client IP from the `CF-Connecting-IP` header if present (as set by Cloudflare), otherwise from the connection. Behind an Ingress controller such as Traefik, the connection comes from the controller, so **all visitors share one limit**. Pages with many thumbnails can then hit the 100 requests per second.
- If Iris is **not** behind Cloudflare, make your proxy drop any `CF-Connecting-IP` header sent by clients; otherwise a client can send a different value on every request and avoid the limit. With Traefik, for example, a `Middleware` with `headers.customRequestHeaders: {"CF-Connecting-IP": ""}` removes it.
- `rate_limit = false` disables the limits; only do that for an instance reachable from a trusted network.

## 6. Expose with an Ingress

Edit the hosts in `ingress.yaml` (and TLS, see below), then:

```sh
kubectl -n iris apply -f ingress.yaml
```

With k3s, Traefik is the default Ingress class, so `ingressClassName` can stay commented out. For HTTPS, add a `tls:` section with a certificate Secret, or a cert-manager issuer annotation if you use cert-manager.

Open `https://photos.example.com`, log in, and upload a photo from the UI (the 追加 button).

## Updating

- **Iris:** change the image tag in `iris.yaml` and `kubectl apply -k .`. The `Recreate` strategy causes a short downtime while the old Pod stops.
- **Configuration:** edit `server.toml` and apply again. The ConfigMap name changes with its content, so Iris restarts with the new configuration.
- **Users:** update the Secret, then `kubectl -n iris rollout restart deployment/iris`.

## Stopping and removing

> [!WARNING]
> `kubectl delete -k .` and `kubectl delete namespace iris` **delete the `iris-storage` PVC**. With k3s' `local-path` (reclaim policy `Delete`) and most dynamic storage classes, **all photos and metadata are deleted with it**. Back up the volume first if you want to keep them.

To stop Iris and Iridescence while keeping the photos:

```sh
kubectl -n iris scale deployment/iris deployment/iridescence --replicas=0
# start again later:
kubectl -n iris scale deployment/iris deployment/iridescence --replicas=1
```

To remove everything, **including all photos**:

```sh
kubectl delete -k .                      # deletes the Deployments, Services, ConfigMap and the PVC (photos)
kubectl delete namespace iris            # also deletes the Secret, and the PVC if it is still there
```
