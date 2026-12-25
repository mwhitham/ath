# Decisions for the optional connector

## D370. Pair one person and one client with one companion

Verify the issuer, audience, subject and client for each call. Match the
pairing on the computer as well. The person approves the record and local
categories there. A selection lasts for the current companion session.
Changing it invalidates approvals and page tokens, even when returning to
the same file. A copy of a database can have identical record IDs and
revision numbers.

The companion polls out. Keep the database, credentials and private
confirmation page on the owner's computer. Forwarding a host token from
the AI client would confuse the two services' audiences. An offline
queue would allow an old request to run after the person changed records.

## D371. Apply the fields a limited app sent

Check the old and new values with the access filter. Keep omitted fields.
Reject hidden fields and edits to collections with hidden elements. The
owner and other roles keep their existing write rules. Replacing a complete
record with its shared view could remove a name, text or location.

Bind a receipt to the actor, client, operation, target and inputs. Store it
in the same transaction as the revision. Check current access before
returning a saved result. A receipt lookup after a lost reply must fail
when the original write never happened. The directory cache alone cannot
decide what a caller may see after revocation.

## D372. Approve a login and a schedule separately for each destination

A new sign-in has its own password-store entry. A person can explicitly
reuse a login. Check the selected file, database ID, host link and login
before using it. Refresh can rotate tokens. A new sign-in changes the
login's identity. Falling back to a provider-wide key could put another
athlete's data in this record.

Before saving a manual pull, compare each fetched page with the reviewed
page. Keep only its digest and the preview report between calls. A
scheduled pull runs through the paired program and checks approval,
expiry, installed job and service grants. The owner can stop just this
record's job. Keep the existing scope of the computer-wide CLI commands.

## D373. Derive trusted task forms from the Rust command definitions

The AI client can request a task by name. The owner enters values and
confirms on the computer. The companion chooses the database path and
constructs the arguments from the command definition. A shell command or
model-supplied confirmation would let the requester change the operation
after review.

Use the CLI's own handlers for owner tasks and the core access filter for
shared results. Keep owner output and files on the device. Supply readable
text and structured data alongside the optional workout chart.
