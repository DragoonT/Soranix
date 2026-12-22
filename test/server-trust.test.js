// server-trust.js: which certificates your yes covers (#100). The ones in test/certs were made with
// openssl for this (no private keys are kept): self, ca -> leaf1, leaf2, other; fake: a forged leaf1.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { accepts, describe, print } = require('../server-trust.js');
const pem = n => fs.readFileSync(path.join(__dirname, 'certs', n + '.crt'), 'utf8');
const cert = (...names) => names.reduceRight((up, n) => ({ data: pem(n), issuerCert: up }), undefined);

test('a certificate made by the server itself: that one only, for the name you said yes to', () => {
  const pin = print(pem('self'));
  assert.equal(describe('localhost', cert('self')).fingerprint, pin);
  assert.ok(accepts(pin, 'localhost', cert('self')));
  assert.ok(!accepts(pin, 'localhost', cert('leaf1', 'ca')));
  assert.ok(!accepts(undefined, 'localhost', cert('self')));
});
test('signed by your own authority: a renewed one is fine, a forged or another name is not', () => {
  const ask = describe('localhost', cert('leaf1', 'ca')), pin = print(pem('ca'));
  assert.equal(ask.fingerprint, pin);
  assert.equal(ask.issuer, 'Home Authority');
  assert.ok(accepts(pin, 'localhost', cert('leaf2', 'ca')));
  assert.ok(!accepts(pin, 'localhost', cert('fake', 'ca')), 'a copy of the authority sent along proves nothing');
  assert.ok(!accepts(pin, 'localhost', cert('other', 'ca')), 'made for another name');
  assert.ok(!accepts(pin, 'localhost', cert('leaf2', 'ca'), Date.parse('2200-01-01')), 'out of date');
  assert.ok(!accepts(pin, 'localhost', cert('leaf2')), 'the authority not sent');
});
test('a forged chain is described by its own certificate, never by the copied authority', () => {
  assert.equal(describe('localhost', cert('fake', 'ca')).fingerprint, print(pem('fake')));
});
