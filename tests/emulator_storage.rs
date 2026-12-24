// Build these tests only with the cloud feature - Purpose: They need the adapters
#![cfg(feature = "cloud_storage")]
// Import the shared builders - Purpose: Real message bytes
mod common;
// Import the builders - Purpose: Shorter names
use common::*;
// Import the process type - Purpose: Run the real program and helpers
use std::process::Command;

// Define a function called enabled - Purpose: Keep cargo test hermetic unless asked
fn enabled(name: &str) -> bool {
    // Read the switch - Purpose: Only 1 turns the tests on
    let on = std::env::var("EMULATOR_TESTS").is_ok_and(|v| v == "1");
    // Conditional block: say that it was skipped - Purpose: A silent pass would hide that
    if !on { println!("SKIPPED {name}: set EMULATOR_TESTS=1 to run against the local emulator"); }
    // Return the switch - Purpose: The test returns early
    on
}

// Define a function called python with a script and arguments - Purpose: Prepare and remove buckets on local emulators only
fn python(script: &str, arguments: &[&str]) {
    // Run the helper - Purpose: Isolated mode
    assert!(Command::new("python3").arg("-I").arg("-c").arg(script).args(arguments).status().unwrap().success(), "emulator preparation failed");
}

// Define the S3 helper - Purpose: moto accepts plain requests
const AMAZON: &str = "import sys,urllib.request as u\nm,p=sys.argv[1:3]\nd=open(sys.argv[3],'rb').read() if len(sys.argv)>3 else None\nu.urlopen(u.Request('http://127.0.0.1:5001/'+p,data=d,method=m,headers={'Content-Type':'application/octet-stream','Authorization':'AWS4-HMAC-SHA256 Credential=testing/20260101/us-east-1/s3/aws4_request, SignedHeaders=host, Signature=0'}))";
// Define the Google helper - Purpose: fake-gcs-server JSON interface
const GOOGLE: &str = "import sys,json,urllib.request as u,urllib.parse as q\nm,p=sys.argv[1:3]\nb='http://127.0.0.1:4443'\nbucket,_,name=p.partition('/')\nif m=='PUT' and not name: u.urlopen(u.Request(b+'/storage/v1/b',json.dumps({'name':bucket}).encode(),{'Content-Type':'application/json'}))\nelif m=='PUT': u.urlopen(u.Request(b+'/upload/storage/v1/b/%s/o?uploadType=media&name=%s'%(bucket,q.quote(name,safe='')),open(sys.argv[3],'rb').read(),{'Content-Type':'application/octet-stream'}))\nelse: u.urlopen(u.Request(b+'/storage/v1/b/%s'%bucket+('/o/'+q.quote(name,safe='') if name else ''),method='DELETE'))";
// Define the Azure helper - Purpose: Sign with the published Azurite development key, which is not a secret
const AZURE: &str = "import sys,hmac,hashlib,base64,email.utils,urllib.request as u\nm,p=sys.argv[1:3]\nk=base64.b64decode('Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==')\nd=open(sys.argv[3],'rb').read() if len(sys.argv)>3 else b''\nblob='/' in p\nh={'x-ms-date':email.utils.formatdate(usegmt=True),'x-ms-version':'2021-08-06'}\nif blob and m=='PUT': h['x-ms-blob-type']='BlockBlob'\ncanon=''.join('%s:%s\\n'%(x,h[x]) for x in sorted(h))\nres='/devstoreaccount1/devstoreaccount1/'+p+('' if blob else '\\nrestype:container')\nct='application/octet-stream'\ns='\\n'.join([m,'','',str(len(d)) if d else '','',ct,'','','','','',''])+'\\n'+canon+res\nh['Content-Type']=ct\nh['Authorization']='SharedKey devstoreaccount1:'+base64.b64encode(hmac.new(k,s.encode(),hashlib.sha256).digest()).decode()\nif m=='PUT': h['Content-Length']=str(len(d))\nu.urlopen(u.Request('http://127.0.0.1:10000/devstoreaccount1/'+p+('' if blob else '?restype=container'),d if m=='PUT' else None,h,method=m))";

// Define a function called run_platform - Purpose: One whole check against one emulator
fn run_platform(label: &str, helper: &str, scheme: &str, environment: &[(&str, &str)], writes: bool) {
    // Name a bucket unique to this tool and run - Purpose: Shared emulators
    let bucket = format!("update-payload-inspector-{label}-{}", std::process::id());
    // Make the local files - Purpose: Seed sources and the schema
    let folder = temporary_folder(label);
    // Write the clean message and the schema - Purpose: Inputs
    std::fs::write(folder.join("clean"), clean_safetensors()).unwrap();
    // Write a dirty message - Purpose: One finding
    std::fs::write(folder.join("dirty"), safetensors_bytes(r#"{"user_rows":{"dtype":"U8","shape":[4],"data_offsets":[0,4]}}"#, &[1, 2, 3, 4])).unwrap();
    // Write the schema - Purpose: Read from the cloud too
    std::fs::write(folder.join("schema"), SCHEMA).unwrap();
    // Create the bucket - Purpose: Must exist
    python(helper, &["PUT", &bucket]);
    // Loop block: seed the objects - Purpose: Inputs in the emulator
    for (key, file) in [("run/a.safetensors", "clean"), ("run/b.safetensors", "dirty"), ("schema.json", "schema")] { python(helper, &["PUT", &format!("{bucket}/{key}"), folder.join(file).to_str().unwrap()]); }
    // Name the report place - Purpose: Cloud when the emulator takes writes
    let report = if writes { format!("{scheme}{bucket}/report.json") } else { folder.join("report.json").to_string_lossy().into_owned() };
    // Define the program call - Purpose: The real binary with only emulator settings
    let run = |words: &[&str]| Command::new(env!("CARGO_BIN_EXE_update_payload_inspector")).args(words).env_clear().envs(environment.iter().copied()).output().unwrap();
    // Run the check - Purpose: Read schema and messages from the emulator
    let output = run(&["check", "--schema", &format!("{scheme}{bucket}/schema.json"), "--messages", &format!("{scheme}{bucket}/run"), "--format", "json", "--output", &report]);
    // One finding expected - Purpose: Exit code one
    assert_eq!(output.status.code(), Some(1), "{}", String::from_utf8_lossy(&output.stderr));
    // Conditional block: read the written report back through the program - Purpose: Prove the write
    if writes { let back = run(&["describe", "--message", &report]); assert_eq!(back.status.code(), Some(0)); assert!(String::from_utf8_lossy(&back.stdout).contains("unsupported_file")); }
    // Otherwise read the local report - Purpose: Same assertion on findings
    else { assert!(std::fs::read_to_string(&report).unwrap().contains("user_rows")); }
    // Loop block: remove what was made - Purpose: Leave the emulator clean
    for key in ["run/a.safetensors", "run/b.safetensors", "schema.json", "report.json"] { if writes || key != "report.json" { python(helper, &["DELETE", &format!("{bucket}/{key}")]); } }
    // Remove the bucket - Purpose: Clean
    python(helper, &["DELETE", &bucket]);
    // Remove the local files - Purpose: Clean
    let _ = std::fs::remove_dir_all(folder);
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the Amazon test - Purpose: moto with dummy credentials
fn amazon_emulator() {
    // Run when enabled - Purpose: Hermetic by default
    if enabled("amazon") { run_platform("amazon", AMAZON, "s3://", &[("AWS_ENDPOINT_URL", "http://127.0.0.1:5001"), ("AWS_ALLOW_HTTP", "true"), ("AWS_ACCESS_KEY_ID", "testing"), ("AWS_SECRET_ACCESS_KEY", "testing"), ("AWS_REGION", "us-east-1")], true); }
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the Azure test - Purpose: Azurite with its development account
fn azure_emulator() {
    // Run when enabled - Purpose: Hermetic by default
    if enabled("azure") { run_platform("azure", AZURE, "abfss://", &[("AZURE_STORAGE_USE_EMULATOR", "true")], true); }
}

// Apply the test attribute - Purpose: Cargo runs it
#[test]
// Define the Google test - Purpose: Reading and listing only, because fake-gcs-server refuses the upload
fn google_emulator() {
    // Run when enabled - Purpose: Hermetic by default
    if enabled("google") { run_platform("google", GOOGLE, "gs://", &[("STORAGE_EMULATOR_HOST", "127.0.0.1:4443")], false); }
}
