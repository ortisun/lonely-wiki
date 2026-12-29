# Install wiki++ on Kubernetes

The Helm chart starts one server in a StatefulSet. It uses a ClusterIP service on port 80 and a persistent volume mounted at `/data`. The container runs as user 1000 with a read-only root filesystem and a temporary directory at `/tmp`.

Use Kubernetes 1.25 or later, Helm, kubectl and a registry accessible to your nodes. Check the cluster context first. This example uses the namespace `knowledge`, the Helm release `team` and a TLS Secret named `team-tls`. Use a different hostname for each application and a separate release name if you install both in one namespace.

## Build the image

Use the 0.2.0 release with the [matching chart++ compiler](online.md#chart-compatibility). Replace the registry address. Build for the architecture of your nodes.

```sh
git clone --branch v0.2.0 https://github.com/ortisun/wiki-pp.git
cd wiki-pp
IMAGE=registry.example.org/knowledge/wiki-pp
docker build --build-context chart-pp=https://github.com/ortisun/chart-pp.git#58e53d4379850df780136575fb66a80932bce818 -t "$IMAGE:0.2.0" .
docker push "$IMAGE:0.2.0"
kubectl config current-context
kubectl create namespace knowledge
```

Skip namespace creation if it already exists. For a private registry, add the name of an existing registry Secret to `imagePullSecrets` as a list of objects such as `[{name: registry-login}]`.

## Prepare credentials

Provide a dedicated PostgreSQL database reachable from the cluster. Its account needs to create tables. The server sets up its schema at startup. The database and its backups are managed separately from this chart.

Create `$HOME/wiki-pp.env` outside your checkout with mode 600. Include one plain `NAME=value` line for each setting, without shell quotes.

* Set `DATABASE_URL` to your PostgreSQL connection URL. Percent-encode special characters in the credentials.
* Add `WIKI_AI_MASTER_KEY` if you manage provider keys in the administration area. Follow the [key backup procedure](assistant.md#installation-master-key).
* Supply sensitive IAM, mail, storage and OTLP credentials here. Set non-sensitive options such as `WIKI_OWNER`, `WIKI_MCP_ENABLED`, `WIKI_CHAT_ENABLED` and `WIKI_ANONYMOUS_ENABLED` under `env` in the values file.
* To edit draw.io diagrams, host draw.io on a separate origin and set `env.DRAWIO_URL` to its HTTPS address. The wiki image includes the chart++ command and needs no separate chart++ server.

```sh
kubectl -n knowledge create secret generic wiki-pp-config --from-env-file="$HOME/wiki-pp.env"
```

Keep credentials out of values files and command arguments. Kubernetes exposes the Secret as environment variables. Restart the StatefulSet after rotating them.

## Mount a PostgreSQL CA

The published 0.2.0 image and chart predate database TLS. To use it, build the
image from the checkout containing this change, use a new image tag in the
values below and install the chart from that same checkout. For a public CA,
append `?sslmode=verify-full` to the database URL. Use `&` if a query already
exists. The Ingress certificate covers a separate connection.

For a private CA, create a Secret containing the provider's public CA bundle
and add `databaseCaSecret: wiki-postgres-ca` at the top level of `team-values.yaml`.

```sh
kubectl -n knowledge create secret generic wiki-postgres-ca --from-file=ca.crt=/path/to/provider-ca.pem
```

Set this URL in the application Secret, replacing the example credentials and host.

```text
DATABASE_URL=postgresql://wiki:PASSWORD@db.example.org:5432/wiki?sslmode=verify-full&sslrootcert=/etc/wiki-pp/postgres/ca.crt&application_name=wiki-pp
```

The chart mounts only `ca.crt`, read-only. Restart the StatefulSet after a CA or
credential change and [verify the wiki sessions](online.md#enable-and-verify).

## Install

Save the following as `team-values.yaml`. Set `host` to the actual DNS name without scheme or path. The application receives it as an HTTPS origin in `WIKI_URL`. Create the TLS Secret in the same namespace and point DNS at the Ingress controller. If you already terminate TLS on an external proxy, omit the Ingress block and route to `team-wiki-pp` on port 80.

```yaml
host: wiki-pp.example.org
existingSecret: wiki-pp-config
image:
  repository: registry.example.org/knowledge/wiki-pp
  tag: 0.2.0
ingress:
  enabled: true
  className: nginx
  tlsSecret: team-tls
persistence:
  size: 5Gi
```

Replace the class name with the controller installed in your cluster. The default storage class must support ReadWriteOnce volumes writable by group 1000. To choose a class, set `persistence.storageClass`. To reuse a claim in the namespace, specify `persistence.existingClaim` before installing. Adjust `resources` for your workload.

```sh
helm upgrade --install team ./deploy/helm/wiki-pp -n knowledge -f team-values.yaml --wait --timeout 5m
kubectl -n knowledge rollout status statefulset/team-wiki-pp
kubectl -n knowledge get pods,pvc,service,ingress
```

You can replace the local chart path with the downloaded [Helm package](https://github.com/ortisun/wiki-pp/releases/download/v0.2.0/wiki-pp-0.2.0.tgz). The application image is built separately.

Verify that `/health` returns HTTP 200. On first start, read the private owner sign-in link with `kubectl -n knowledge logs statefulset/team-wiki-pp` in a private terminal. Complete the [initial sign-in](quick-start.md) immediately. Restrict access to the logs. Enable WebSocket upgrades on your proxy for collaborative editing.

## Upgrade or remove

Follow the [database upgrade and recovery plan](online.md#update). Back up the database, volume and Secrets. Read the release notes for schema changes. Build and push the new image under the matching version tag and run the same upgrade command from the new checkout. The image tag defaults to the chart's application version. Keep the same Helm release name, namespace and claim settings. A single replica implies a brief interruption. To expand a claim, use the storage provider's procedure, since the StatefulSet volume template is immutable.

Use `helm history team -n knowledge` to inspect revisions. If the database is compatible, use `helm rollback team REVISION -n knowledge --wait` with the previous revision number. This only rolls back Kubernetes resources. Restore data separately when needed.

Run `helm uninstall team -n knowledge` to remove the server. The claim, external Secrets and database remain. Keep backups before deleting any retained resources.
