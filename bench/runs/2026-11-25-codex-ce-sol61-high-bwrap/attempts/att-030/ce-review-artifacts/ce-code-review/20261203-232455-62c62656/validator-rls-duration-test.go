package rls
import (
 "math"
 "testing"
 "time"
 "github.com/golang/protobuf/ptypes"
 "google.golang.org/protobuf/types/known/durationpb"
)
func TestValidatorOverflowConfigDuration(t *testing.T) {
 for _,seconds:=range []int64{-10000000000,10000000000} {
   d:=&durationpb.Duration{Seconds:seconds}
   _,oldErr:=ptypes.Duration(d)
   got,err:=convertDuration(d)
   want:=time.Duration(math.MaxInt64); if seconds<0 {want=time.Duration(math.MinInt64)}
   if oldErr==nil || err!=nil || got!=want {t.Fatalf("seconds=%d old=%v got=%v err=%v",seconds,oldErr,got,err)}
   t.Logf("seconds=%d old error=%v current interval=%v error=%v",seconds,oldErr,got,err)
 }
}
