package transport
import (
 "context"
 "math"
 "testing"
 "time"
 "github.com/golang/protobuf/ptypes"
 v3lrspb "github.com/envoyproxy/go-control-plane/envoy/service/load_stats/v3"
 v3lrsgrpc "github.com/envoyproxy/go-control-plane/envoy/service/load_stats/v3"
 "google.golang.org/grpc/grpclog"
 internalgrpclog "google.golang.org/grpc/internal/grpclog"
 "google.golang.org/protobuf/types/known/durationpb"
)
type validatorLRSStream struct {
 v3lrsgrpc.LoadReportingService_StreamLoadStatsClient
 response *v3lrspb.LoadStatsResponse
}
func (s validatorLRSStream) Recv() (*v3lrspb.LoadStatsResponse,error) {return s.response,nil}
func TestValidatorOverflowLoadInterval(t *testing.T) {
 tr:=&Transport{logger:internalgrpclog.NewPrefixLogger(grpclog.Component("validator"), "")}
 for _,seconds:=range []int64{-10000000000,10000000000} {
   d:=&durationpb.Duration{Seconds:seconds}
   _,oldErr:=ptypes.Duration(d)
   if oldErr==nil {t.Fatalf("expected old API overflow rejection: %v",d)}
   stream:=validatorLRSStream{response:&v3lrspb.LoadStatsResponse{LoadReportingInterval:d}}
   clusters,interval,err:=tr.recvFirstLoadStatsResponse(stream)
   if err!=nil {t.Fatalf("unexpected current rejection: %v",err)}
   if seconds<0 {
     if interval!=time.Duration(math.MinInt64) {t.Fatalf("interval=%v",interval)}
     func(){
       defer func(){if p:=recover();p==nil {t.Error("expected NewTicker panic")}else{t.Logf("negative overflow accepted; sendLoads panic=%v",p)}}()
       tr.sendLoads(context.Background(),stream,clusters,interval)
     }()
   } else if interval!=time.Duration(math.MaxInt64) {t.Fatalf("interval=%v",interval)}
   t.Logf("seconds=%d old error=%v current interval=%v error=%v",seconds,oldErr,interval,err)
 }
}
