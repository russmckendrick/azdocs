# Permission diagnostics

[Usage](README.md) · [Connect to Azure](configuration.md)

azdocs only needs to read. **Test connection**, or `azdocs check`, signs in, lists
the subscriptions it can see and looks at what the identity is allowed to do.

```sh
azdocs check                              # a readable summary
azdocs --tenant acme check --format json  # for scripts
```

## What the result means

| Result | What it usually means | What to do |
|---|---|---|
| **Read-only** | Reader, or equivalent, everywhere that was checked | Nothing |
| **Broader grants found** | The same identity can also change something | Use a separate service principal for azdocs, with Reader only |
| **Unable to verify** | It may not read its own role assignments, or a role has conditions | Check the assignments in the Azure Portal |

This is advice. A warning does not stop a collection, and azdocs never tries to
change anything, whatever the result. A failed sign-in does stop it.

## What it cannot tell you

It looks at active Azure role assignments on the subscriptions it can see, going
by what each role permits rather than its name. It does not cover access lists
inside a service, roles you can activate but have not, other sign-in systems, or
subscriptions it cannot see. So **Read-only** is good evidence, not a certificate.

Microsoft explains
[role assignments](https://learn.microsoft.com/en-us/azure/role-based-access-control/role-assignments-list-rest) and
[role definitions](https://learn.microsoft.com/en-us/azure/role-based-access-control/role-definitions).

Next: [Collecting](collecting.md)
