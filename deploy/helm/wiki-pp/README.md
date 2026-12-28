# wiki++ server with external PostgreSQL

Follow the [Kubernetes installation guide](https://ortisun.github.io/wiki-pp/kubernetes/) to build the server image and create the application Secret. The chart requires `image.repository`, `host` and `existingSecret`. Keep credentials out of Helm values. See `values.yaml` for storage, Ingress, resource and registry settings.
