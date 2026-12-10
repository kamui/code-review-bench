package grpc_test
import (
 "testing"
 old "github.com/golang/protobuf/proto"
 "google.golang.org/grpc/encoding"
 _ "google.golang.org/grpc/encoding/proto"
 legacy "google.golang.org/grpc/reflection/grpc_testing_not_regenerate"
)
func TestValidatorLegacyCodec(t *testing.T) {
 m := &legacy.SearchRequestV3{Query: "q"}
 data, err := old.Marshal(m)
 if err != nil {t.Fatal(err)}
 c := encoding.GetCodec("proto")
 _, marshalErr := c.Marshal(m)
 unmarshalErr := c.Unmarshal(data, &legacy.SearchRequestV3{})
 if marshalErr == nil || unmarshalErr == nil {t.Fatalf("expected both rejections: marshal=%v unmarshal=%v", marshalErr, unmarshalErr)}
 t.Logf("legacy marshal accepted by old API, current codec Marshal=%v; Unmarshal=%v", marshalErr, unmarshalErr)
}
