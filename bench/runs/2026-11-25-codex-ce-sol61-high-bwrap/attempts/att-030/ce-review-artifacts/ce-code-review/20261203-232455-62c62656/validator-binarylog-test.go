package binarylog_test
import (
 "testing"
 old "github.com/golang/protobuf/proto"
 blog "google.golang.org/grpc/internal/binarylog"
 legacy "google.golang.org/grpc/reflection/grpc_testing_not_regenerate"
)
func TestValidatorLegacyBinaryLog(t *testing.T) {
 m := &legacy.SearchRequestV3{Query: "q"}
 data, err := old.Marshal(m)
 if err != nil || len(data)==0 {t.Fatalf("old marshal=%x err=%v", data, err)}
 ml := blog.NewTruncatingMethodLogger(100,100)
 for _, cfg := range []blog.LogEntryConfig{&blog.ServerMessage{Message:m}, &blog.ClientMessage{Message:m}} {
   got := ml.Build(cfg).GetMessage()
   if got.GetLength()!=0 || len(got.GetData())!=0 {t.Fatalf("expected empty log, got %v",got)}
   t.Logf("legacy %T old marshal length=%d, binary log length=%d data=%x", cfg, len(data), got.GetLength(), got.GetData())
 }
}
