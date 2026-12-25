//! The trusted view supplies a private name. Only an approved correction reaches
//! Store::apply, where the revision, access epoch and receipt share a transaction.

use athleticstandard::access::{app_correction, AccessDescription, Filter};
use athleticstandard::model::{time::now_utc, BecameKnownAtBasis, RecordActor, RecordData, RecordType};
use athleticstandard::store::{hosting::WriteReceipt, write::StaleStyle, Changes, Correction, ExtensionsUpdate, Store};
use athleticstandard::{Error, Result};
use serde_json::{json, Value};

use super::{field, Lookup};

pub fn edit(store: &mut Store, input: &Value, access: &AccessDescription) -> Result<Value> {
    let denied = || Error::refused("That workout is unavailable");
    let now = now_utc();
    let record_id = field(input, "record_id")?;
    let current =
        store.get_record(record_id)?.filter(|r| r.record_type() == RecordType::WorkoutSession).ok_or_else(denied)?;
    let lookup = Lookup(store);
    let filter = Filter::new(access, &now, &lookup);
    if !filter.shows_record(&current.to_value()) {
        return Err(denied());
    }
    let expected = input["expected_revision"].as_u64().ok_or_else(denied)?;
    let private = input["private"] == true;
    if input["op"] == "owner_name" {
        return Ok(json!({"name":current.data.to_value()["name"], "revision":current.current_revision}));
    }
    let fields = &input["fields"];
    let data = if private {
        let name = field(fields, "name")?;
        let mut data = current.data.to_value();
        data["name"] = json!(name);
        data
    } else {
        app_correction(access, &current, fields, &now, &lookup).map_err(Error::refused)?
    };
    let record = RecordData::decode(current.record_type(), &data).map_err(|_| denied())?;
    let receipt = WriteReceipt {
        principal_id: field(input, "actor")?.to_owned(),
        client_id: field(input, "client")?.to_owned(),
        request_id: field(input, "request_id")?.to_owned(),
        operation: format!("edit/{record_id}"),
        request_digest: field(input, "fingerprint")?.to_owned(),
    };
    if let Some(found) = store.find_receipt(&receipt.principal_id, &receipt.client_id, &receipt.request_id)? {
        if receipt.operation != found.operation || found.request_digest != receipt.request_digest {
            return Err(denied());
        }
        return Ok(found.result);
    }
    if input["receipt_only"] == true {
        return Err(denied());
    }
    let changes = Changes {
        receipt: Some(receipt),
        expected_access_epoch: Some(input["epoch"].as_u64().ok_or_else(denied)?),
        corrections: vec![Correction {
            record_id: record_id.to_owned(),
            expected_revision: expected,
            data: record,
            extensions: ExtensionsUpdate::Keep,
            changed_by: RecordActor::Athlete,
            became_known_at: None,
            became_known_at_basis: BecameKnownAtBasis::LocalWrite,
            stale_style: StaleStyle::Revision,
        }],
        ..Changes::default()
    };
    let written = store.apply(changes)?;
    Ok(json!({"records":[{"record_id":record_id,"revision":expected+1}],"database_revision":written.database_revision}))
}
