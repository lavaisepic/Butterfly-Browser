#!/bin/sh
# Deletes everything Butterfly has saved on this Mac. Run: sh clean-data.sh
echo "This DELETES everything Butterfly has saved on this Mac account:"
echo "  settings, history, bookmarks, open tabs, download list,"
echo "  cookies and logins, and cache."
echo "Files in your Downloads folder are NOT touched. This cannot be undone."
echo
printf "Type YES and press Enter: "
read -r ok
case "$ok" in
  [Yy][Ee][Ss]) ;;
  *) echo "Nothing was deleted."; exit 0 ;;
esac
[ -n "$HOME" ] || { echo "No home folder found. Nothing was deleted."; exit 1; }
pkill -x butterfly 2>/dev/null && sleep 2

lib="$HOME/Library"
id=com.lavaisepic.butterfly
# The second name in each pair is used when the program runs outside Butterfly.app.
set -- "$lib/Application Support/Butterfly" \
  "$lib/WebKit/$id" "$lib/WebKit/butterfly" \
  "$lib/Caches/$id" "$lib/Caches/butterfly" \
  "$lib/HTTPStorages/$id" "$lib/HTTPStorages/butterfly" \
  "$lib/HTTPStorages/$id.binarycookies" "$lib/HTTPStorages/butterfly.binarycookies" \
  "$lib/Cookies/$id.binarycookies" "$lib/Cookies/butterfly.binarycookies" \
  "$lib/Saved Application State/$id.savedState" \
  "$lib/Preferences/$id.plist"
command -v defaults >/dev/null && defaults delete "$id" >/dev/null 2>&1
rm -rf -- "$@"

left=
for f in "$@"; do
  [ -e "$f" ] && { echo "Could not delete: $f"; left=1; }
done
echo
if [ -n "$left" ]; then echo "Restart the Mac and run this again."; else echo "Done. Butterfly will now start like new."; fi
