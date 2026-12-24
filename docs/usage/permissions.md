# Permission diagnostics

**Test connection**, `azdocs check`, collection preflight and live query
preflight share one Rust diagnostic. Tests authenticate the selected identity,
list visible subscriptions, identify configured subscriptions that are not
visible, inspect Azure RBAC evidence and record the check time.

| Verdict | Meaning |
|---|---|
| Read-only grants in checked scopes | All inspected permission blocks contain only read grants after their own exclusions, and coverage completed. |
| Broader grants found | At least one inspected block grants a non-read operation. This warning remains visible even if another scope is unverifiable. |
| Unable to verify | Identity, assignments, definitions, conditions or permission patterns prevent a complete read-only determination. |

These are advisory warnings. Authentication failures stop the operation. A
warning does not stop an authorised collection or live query, and the check
never attempts writes. Desktop results show roles, affected scopes, visible and
inaccessible subscriptions, coverage limitations and time. Collection feedback
retains its permission warning. A draft test belongs only to that draft;
identity, credential or scope edits invalidate it. Live execution checks again.

## Try it

```sh
azdocs check                              # a readable summary
azdocs --tenant acme check --format json  # for scripts
```

## What to do about each verdict

| Verdict | What it usually means | What to do |
|---|---|---|
| Read-only | The identity has Reader, or equivalent, everywhere that was inspected | Nothing |
| Broader grants | The same application also holds a role that can change things | Use a separate service principal for azdocs, with Reader only |
| Unable to verify | The identity may not read its own role assignments, or a role is conditional | Check the assignments in the Azure Portal. Collection still works |

## How it decides, and its limits

The role's **permissions** decide the verdict, never its name: `Actions` less
`NotActions`, and `DataActions` less `NotDataActions`, for every assignment at,
above and below each subscription, including through groups. No Microsoft Graph
permission is needed, and nothing is ever written to test it.

This is evidence about active Azure RBAC assignments in the checked scopes. It
does not certify effective access across a tenant, service-level access lists,
eligible roles that are not activated, or other sign-in systems.

Microsoft's descriptions:
[listing assignments](https://learn.microsoft.com/en-us/azure/role-based-access-control/role-assignments-list-rest) and
[role definitions](https://learn.microsoft.com/en-us/azure/role-based-access-control/role-definitions).

Next: [Collecting](collecting.md)
