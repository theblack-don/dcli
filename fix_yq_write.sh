#!/bin/bash

# Replace the enable module write (line 446)
sed -i '445,446d' dcli
sed -i '444a\  yq -i ".enabled_modules += [\"'${module_name}'\"]" "$CONFIG_FILE"' dcli

# Replace the disable module write (line ~469, now shifted)
# Find and replace the disable section
perl -i -pe '
if (/config=\$\(echo "\$config" \| yq/) {
  $disable = 1;
}
if ($disable && /echo "\$config" \| yq -P > "\$CONFIG_FILE"/) {
  $_ = "";
  $disable = 0;
}
if ($disable && /config=/) {
  $_ = q(  yq -i ".enabled_modules = (.enabled_modules | map(select(. != \"'\''${module_name}'\''\")))") . qq(" "\$CONFIG_FILE"\n);
  $disable = 0;
}
' dcli

echo "Fixed yq write operations to use in-place editing"
