const fs = require("node:fs"),
  crypto = require("node:crypto");
const file = process.argv[2];
const key = crypto.createPrivateKey({
  key: Buffer.from(fs.readFileSync(0, "utf8").trim(), "base64"),
  format: "der",
  type: "pkcs8",
});
const pub = crypto.createPublicKey(key);
if (
  key.asymmetricKeyType !== "ed25519" ||
  !pub
    .export({ format: "der", type: "spki" })
    .subarray(-32)
    .equals(fs.readFileSync("src/release.pub"))
)
  throw Error("Different signing key");
const message = fs.readFileSync(file);
const sig = crypto.sign(null, message, key);
if (!crypto.verify(null, message, pub, sig))
  throw Error("Signature verification failed");
fs.writeFileSync(file + ".sig", sig);
