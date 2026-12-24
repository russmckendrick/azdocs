# Connect to Azure

[Usage](README.md) · [Installation](installation.md) · [Collecting](collecting.md)

azdocs signs in as a **service principal**: an identity for a program, with its
own password. Give it the **Reader** role and it can look, but not change
anything.

You need three values:

| Value | Also called |
|---|---|
| Directory (tenant) ID | `tenant` |
| Application (client) ID | `appId` |
| Client secret | `password` |

## 1. Create the service principal

You need permission to register applications and to assign roles. If you do not
have it, send this section to whoever does.

### With the Azure CLI

```sh
az ad sp create-for-rbac --name azdocs-reader --role Reader \
    --scopes /subscriptions/<subscription-id>
```

It prints all three values. Repeat `--scopes` values to cover several
subscriptions, or give a management group to cover everything under it:

```sh
az ad sp create-for-rbac --name azdocs-reader --role Reader \
    --scopes /providers/Microsoft.Management/managementGroups/<group-name>
```

### In the Azure Portal

1. **Microsoft Entra ID › App registrations › New registration.** Name it
   `azdocs-reader` and register it. Copy the **Application (client) ID** and
   **Directory (tenant) ID**.
2. **Certificates & secrets › New client secret.** Copy the **Value** now; it is
   shown only once.
3. Open the subscription (or management group), then **Access control (IAM) › Add
   › Add role assignment**. Choose **Reader**, then select `azdocs-reader`.

A new assignment can take a few minutes to work.

## 2. Tell azdocs

### In the desktop app

**Settings › Tenants** › add a tenant › paste the three values › **Test
connection** › **Save changes**.

### In a terminal

```sh
azdocs init     # asks for the values
azdocs check    # signs in and lists what it can see
```

The secret goes into your system's password store (Keychain, Credential Manager or
Secret Service), never into a file.

## 3. Check what it can see

`azdocs check`, or **Test connection**, should list every subscription you expect.
If some are missing, the role has not been assigned there. It also warns if the
identity can do more than read; see [permission diagnostics](permissions.md).

## Common setups

**One estate on your own computer.** The steps above are all you need.

**Several customers or directories.** Add a named tenant for each, and choose with
`--tenant` or the picker in the app:

```sh
azdocs --tenant acme collect
azdocs --tenant northwind report --format pdf
```

**A server or pipeline with no password store.** Keep the secret in an
environment variable, and tell azdocs its name:

```sh
AZDOCS_TENANT_ID=… AZDOCS_CLIENT_ID=… \
  azdocs init --non-interactive --secret-env AZDOCS_ACME_SECRET
```

**Azure Government or Azure China.** Set the [cloud](../reference/configuration-file.md#sovereign-clouds).

## When the secret expires

Secrets expire. Create a new one (**Certificates & secrets**, as above), then
update it in **Settings › Tenants**, or:

```sh
azdocs --tenant <name> config set-secret
```

## More settings

Required tags, report branding, retries and the file's full format are in
[the configuration file](../reference/configuration-file.md).

Next: [Collecting](collecting.md)
