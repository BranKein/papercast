resource "aws_kms_key" "jwt" {
  description              = "Papercast v0 ES256 JWT signing key"
  customer_master_key_spec = "ECC_NIST_P256"
  key_usage                = "SIGN_VERIFY"
  deletion_window_in_days  = 30
  enable_key_rotation      = false
}

resource "aws_kms_alias" "jwt" {
  name          = "alias/papercast-jwt"
  target_key_id = aws_kms_key.jwt.key_id
}
