#!/bin/sh
# On the Hodor administration host, route only the dedicated wiki application.
# The operator creates the connector and reviews its trust settings first.
set -eu
: "${HODOR_TENANT:?Set the Hodor tenant slug}"
: "${HODOR_APPLICATION_ID:?Set the application ID, not the client ID}"
: "${HODOR_PROVIDER_ALIAS:?Set the existing connector alias}"
case "${IAM_PROVIDER:-}" in
  saml2) kind=saml ;;
  ldap) kind=ldap ;;
  *) echo 'Choose IAM_PROVIDER=saml2 or ldap.' >&2; exit 2 ;;
esac
exec hodor-cli routing add --tenant "$HODOR_TENANT" \
  --application "$HODOR_APPLICATION_ID" --name "Wiki via $kind" \
  --provider "$HODOR_PROVIDER_ALIAS" --own-ways off
