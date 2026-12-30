#!/usr/bin/env bash
# CurseForge API 키로 모드팩 파일을 받을 수 있는지 확인
# 응답 코드, 개수, 호스트 이름, downloadUrl이 없는 파일의 번호만 출력. API 키와 파일 이름은 출력하지 않음
set -euo pipefail

api=https://api.curseforge.com
cdn=https://edge.forgecdn.net
# Craft to Exile 2에 포함된 파일
files=(
  4203277 4573946 4577022 4578262 4580104 4587024 4587214 4587408 4591193 4594475 4594849 4597420 4598640
  4600191 4605985 4606534 4612195 4612367 4612683 4613538 4614797 4615218 4618572 4624775 4627634 4627738
  4628693 4646682 4650073 4650325 4652060 4654401 4658750 4662781 4671079 4672356 4680832 4681380 4684054
  4687219 4688940 4703671 4704501 4706149 4706669 4706949 4707887 4711316 4715408 4716086 4721662 4731559
  4736227 4766090 4769063 4769083 4769439 4769489 4769514 4769518 4770828 4772710 4781713 4787119 4789152
  4796879 4810975 4816001 4838266 4844585 4849958 4883003 4884976 4901194 4907288 4917082 4922027 4939735
  4956449 4958556 4977726 4981380 4983862 4985588 4992038 5010316 5016280 5022313 5028413 5046069 5057880
  5065825 5079759 5086320 5090810 5093785 5096038 5101229 5109692 5118729 5125710 5133720 5137938 5176879
  5181098 5182632 5189256 5193465 5193815 5200949 5227282 5271360 5278429 5278538 5280609 5281700 5284015
  5284016 5285008 5324825 5327218 5331760 5338457 5341751 5343785 5351581 5351596 5363614 5375681 5388736
  5401804 5422341 5438560 5468648 5503516 5512076 5529869 5543547 5566900 5603815 5605622 5612360 5625925
  5634071 5644158 5659871 5666519 5681725 5693368 5698791 5703251 5706069 5729105 5760231 5769971 5772681
  5775841 5777386 5778734 5803518 5813138 5816336 5828475 5838149 5848512 5849456 5906086 5918840 5937417
  5940443 5960200 5969233 6017258 6017261 6020952 6045369 6061309 6185425 6186385 6186418 6186971 6192869
  6209338 6231176 6237236 6237884 6240763 6241090 6259758 6274231 6274623 6289991 6290448 6293742 6296598
  6307432 6311230 6315241 6321756 6350945 6354624 6402486 6418456 6429243 6450982 6459777 6505541 6548219
  6557049 6615082 6645990 6701229 6742615 6762655 6800846 6803653 6825975 6832591 6834270 6863220 6863783
  6891922 6918565 6931667 6935203 6945288 6953952 6956345 6963346 7041304 7048376 7069098 7143840 7150558
  7164893 7171906 7172469 7225253 7232503 7236128 7263076 7283583 7287334 7291067 7304117 7309652 7331172
  7353637 7366161 7382267 7386520 7417249 7436494 7440331 7451460 7454483 7469697 7476570 7488030 7499810
  7508764 7527943 7529012 7554859 7568893 7573740 7589481 7606230 7609709 7612291 7612389 7612607 7612645
  7612769 7613218 7613269 7613277 7618714 7627954 7628634 7636232 7669420 7699589 7703340 7704742 7731017
  7738299 7753949 7772873 7815705 7872374 7880472 7884611 7886729 7892927 7892948 7917933 7920135 7962587
  7985699 7986008 8006125 8007049 8019497 8019501 8020595 8038456 8042994 8070773 8078538 8080970 8081375
  8082824 8110699 8112479 8119981 8130965 8155852 8198495 8203724 8211720 8214170 8219677 8226927 8254299
  8255932 8274803 8274895 8282239 8285794 8286304 8287086 8287354 8298673 8299030 8304882 8306331 8315977
  8318059 8322142 8341458 8348481 8357966 8358513 8366258 8419086 8447973 8462759 8479276 8521309 8528887
  8538862 8540922 8545415 8552902 8563412 8569648 8588962 8590535 8590965 8591767 8595221 8623056 8657397
  8675977 8677304 8688287 8690427 8697044 8702079 8719374 8725611 8726911 8730828 8745730 8746423 8752289
  8752594 8765179 8774721 8779054 8786001 8790496 8791766 8791767 8791862 8794766 8796589 8820589 8827009
  8827448 8827473 8832557 8837303 8839328 8845923 8848924 8849482 8849836 8849965 8849981 8851453 8851456
  8851457 8852784 8852787 8852934
)

umask 077
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
# 명령줄에 남지 않도록 헤더를 파일로 전달
printf 'x-api-key: %s\n' "${MORU_CURSEFORGE_API_KEY:?}" > "$folder/key"
unset MORU_CURSEFORGE_API_KEY

# <저장할 이름> <curl 인수…>
ask() {
  local name=$1 status
  shift
  status=$(curl -sS --max-time 60 -H "@$folder/key" -o "$folder/$name" -w '%{http_code}' "$@") || true
  echo "$name: $status, JSON $(jq -e .data "$folder/$name" > /dev/null 2>&1 && echo yes || echo no)"
}

host() {
  local rest=${1#*://}
  echo "${rest%%/*}"
}

# 첫 바이트를 요청하고 응답 코드를 출력. 리디렉션 주소는 next에 저장
# <주소> <키 전송: yes, no> <curl 인수…>
next=
get() {
  local url=$1 key=$2 with=() answer
  shift 2
  case $(host "$url") in
    *.forgecdn.net | *.curseforge.com) ;;
    *) key=no ;;
  esac
  if [ "$key" = yes ]; then with=(-H "@$folder/key"); fi
  answer=$(curl -sS --max-time 60 "${with[@]}" "$@" -o "$folder/bytes" -w '%{http_code} %{redirect_url}' "$url") || true
  status=${answer%% *} next=${answer#* }
  echo "  $(host "$url"), key $key: $status, $(stat -c %s "$folder/bytes" 2> /dev/null || echo 0) bytes"
  rm -f "$folder/bytes"
}

# 리디렉션을 하나씩 따라감. 키가 필요한 호스트인지 확인하기 위해 두 번째 호스트부터는 키 없이 먼저 요청
follow() {
  # edge.forgecdn.net은 Range가 있으면 404로 응답
  get "$1" yes
  local url
  for _ in 1 2 3; do
    if [ -z "$next" ]; then return; fi
    url=$next
    get "$url" no -r 0-0
    if [ "$status" = 401 ] || [ "$status" = 403 ]; then get "$url" yes -r 0-0; fi
  done
}

ask game "$api/v1/games/432"
ask search "$api/v1/mods/search?gameId=432&classId=4471&pageSize=1"

half=$(((${#files[@]} + 1) / 2))
for part in 1 2; do
  jq -n '{fileIds: $ARGS.positional}' --jsonargs "${files[@]:(part - 1) * half:half}" > "$folder/ids"
  ask "files-$part" -H 'content-type: application/json' --data-binary "@$folder/ids" "$api/v1/mods/files"
done
jq -s 'map(.data // []) | add | sort_by(.fileLength)' "$folder"/files-[12] > "$folder/all" 2> /dev/null || echo '[]' > "$folder/all"
count() { jq "map(select($1)) | length" "$folder/all"; }
echo "files: asked ${#files[@]}, found $(count true), downloadUrl null $(count '.downloadUrl == null')"
echo "files: without hashes $(count '(.hashes // []) == []'), without SHA-1 $(count '(.hashes // []) | all(.algo != 1)')"
echo "files: fields $(jq -r '.[0] // {} | keys | join(" ")' "$folder/all"), hash algorithms $(jq -c '[.[].hashes[]?.algo] | unique' "$folder/all")"
echo "files without downloadUrl (modId fileId fileLength):"
jq -r 'map(select(.downloadUrl == null))[:60][] | "  \(.modId) \(.id) \(.fileLength)"' "$folder/all"

open=$(jq -r 'map(select(.downloadUrl != null))[0].downloadUrl // empty' "$folder/all")
closed=$(jq -r --arg cdn "$cdn" 'map(select(.downloadUrl == null))[0] // empty
  | "\($cdn)/files/\(.id / 1000 | floor)/\(.id % 1000)/\(.fileName | @uri)"' "$folder/all")

if [ -n "$open" ]; then
  echo "file with downloadUrl:"
  follow "$open"
  echo "the same with Range, and without the key:"
  get "$open" yes -r 0-0
  get "$open" no
fi
if [ -n "$closed" ]; then
  echo "file without downloadUrl:"
  follow "$closed"
fi
