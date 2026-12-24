<h1 align="center">Update Payload Inspector</h1>

<p align="center">Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=for-the-badge" alt="license Apache-2.0">
  <img src="https://img.shields.io/badge/language-Rust-orange?style=for-the-badge" alt="language Rust">
  <img src="https://img.shields.io/badge/version-0.1.0-blue?style=for-the-badge" alt="version 0.1.0">
</p>

<p align="center"><strong>Checks captured federated training messages against a declared tensor schema and lists everything that is not an allowed weight update.</strong></p>

---

## What is Update Payload Inspector?

In federated training, many devices each train a model on their own data and send back only small changes to the model, called weight updates. The privacy promise holds only if every message really contains just a weight update. This tool checks saved copies of the messages: you declare which tensors (named blocks of numbers) may be sent, and it reports everything else.

> It **cannot** detect data hidden inside the numbers of a tensor that has a declared name, shape and type, and it does not show that weight updates leak no information.

## What it finds

| Rule | Meaning |
|---|---|
| `undeclared_tensor` | a tensor whose name is not in the schema |
| `missing_tensor` | a required tensor that is absent |
| `wrong_data_type`, `wrong_shape` | a declared tensor in the wrong form |
| `tensor_too_large`, `message_too_large` | over a byte limit |
| `non_tensor_content` | undeclared metadata, extra archive members, tables and object arrays, uncovered or trailing bytes, comments, extra or repeated fields, unsupported files |

It reads **safetensors**, **NumPy npz** and **protobuf** (with the field numbers declared in the schema), using header and length arithmetic only. It never runs code from a message and never loads pickle data.

## Build and use

```sh
cargo build --release
./target/release/update_payload_inspector check --schema conformance/tensor_schema.json \
    --messages conformance/cases/hidden_tensor_named_user_rows/captures
./target/release/update_payload_inspector describe --message update.safetensors
```

A schema:

```json
{
  "schema_version": 1,
  "maximum_message_bytes": 65536,
  "tensors": [
    {"name": "layer.weight", "shape": ["*", 2], "data_type": "F32", "maximum_bytes": 1024},
    {"name": "layer.bias", "shape": [2], "data_type": "F32", "required": false}
  ],
  "allowed_metadata": {"format": 2}
}
```

| Exit code | Meaning |
|---|---|
| 0 | success |
| 1 | at least one violation |
| 2 | configuration or schema error |
| 3 | unreadable input or location (this outranks 1) |
| 4 | internal error |

## Cloud storage (optional)

Build with `--features cloud_storage` to use `gs://`, `s3://` and `abfss://` locations. The default build has no network code.

| Platform | Tested against | Real cloud |
|---|---|---|
| Amazon (`s3://`) | moto emulator: read, list, write | not tested |
| Azure (`abfss://`) | Azurite emulator, blob interface: read, list, write | not tested |
| Google (`gs://`) | fake-gcs-server emulator: read, list | not tested; writes untested |
| Local files | tests on one Linux machine | macOS and Windows untested |

## Tests

`cargo test` runs 50 tests; `EMULATOR_TESTS=1 cargo test --all-features` runs 54 (the emulators must already be running on localhost). All passed on one Linux machine, and `cargo clippy --all-targets --all-features` reports no warnings. No message produced by a real federated framework has been tested yet.

## The documents

* [`docs/`](docs/) - the design documents; `6_Completion` lists what was and was not tested
* [`paper/`](paper/) - the paper that describes the tool
* [`schemas/`](schemas/) - JSON schemas for the tensor schema and both reports
* [`conformance/`](conformance/) - example messages with exact expected reports
* [`CONSTITUTION.md`](CONSTITUTION.md) - the rules of this family of tools

## License

Apache-2.0.
